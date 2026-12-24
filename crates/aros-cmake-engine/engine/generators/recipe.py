#!/usr/bin/env python3
"""Runs one generator command that the transpiler read from a port recipe.

The command writes into a private staging directory. Every declared product is
then published atomically, so a failed generator leaves the previous files in
place. The first product goes to standard output, where the caller expects it.

usage: SOURCE_ROOT BUILD_ROOT SCRIPT OUTPUT [--python-path=DIR]...
       [--tool-version=VERSION] [--stdout] python|sh|cbindgen|text ARGUMENT...

`@PRODUCT@/PATH` in an argument is PATH below the staging directory.
`@PYTHON@` is the interpreter running this driver.
"""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys

MARKER = "@PRODUCT@/"


def fail(message: str) -> "NoReturn":
    raise SystemExit(f"recipe.py: {message}")


def product_path(root: Path, raw: str) -> Path:
    relative = Path(raw)
    if not raw or relative.is_absolute() or ".." in relative.parts:
        fail(f"unsafe product {raw!r}")
    return root / relative


def main() -> None:
    if len(sys.argv) < 6:
        fail("missing arguments")
    source_root, build_root, script, output = (
        Path(argument).resolve() for argument in sys.argv[1:5]
    )
    arguments = sys.argv[5:]
    if not script.is_file():
        fail(f"generator input is not a regular file: {script}")
    try:
        products = [output.relative_to(build_root).as_posix()]
    except ValueError:
        fail(f"product escapes {build_root}: {output}")
    products += filter(None, os.environ.get("AROS_GENERATOR_SIBLINGS", "").split(":"))

    python_path = []
    version = None
    stdout = False
    while arguments and arguments[0].startswith("--"):
        option, _, value = arguments.pop(0).partition("=")
        if option == "--python-path":
            python_path.append(value)
        elif option == "--tool-version":
            version = value
        elif option == "--stdout":
            stdout = True
        else:
            fail(f"unknown option {option}")
    if not arguments:
        fail("missing tool")
    tool = arguments.pop(0)
    if stdout and len(products) != 1:
        fail("standard output is exactly one product")

    # A fixed name keeps the staging path out of the reproducible output.
    key = hashlib.sha256(products[0].encode("utf-8")).hexdigest()[:16]
    work = build_root / ".generator-work" / key
    shutil.rmtree(work, ignore_errors=True)
    staged = [product_path(work, product) for product in products]
    for path in staged:
        path.parent.mkdir(parents=True, exist_ok=True)

    environment = os.environ.copy()
    environment["PYTHONDONTWRITEBYTECODE"] = "1"
    environment["PYTHONPATH"] = os.pathsep.join(
        filter(None, [*python_path, environment.get("PYTHONPATH", "")])
    )

    def run(command: list[str]) -> bytes:
        result = subprocess.run(
            command, cwd=source_root, env=environment, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
        if result.returncode != 0:
            sys.stderr.buffer.write(result.stderr)
            fail(f"generator exited with status {result.returncode}: {command[0]}")
        return result.stdout

    try:
        arguments = [
            sys.executable if argument == "@PYTHON@"
            else argument.replace(MARKER, f"{work}/")
            for argument in arguments
        ]
        if tool == "text":
            data = (" ".join(arguments) + "\n").encode("utf-8")
        elif tool == "python":
            data = run([sys.executable, "-B", str(script), *arguments])
        elif tool == "sh":
            data = run(["/bin/sh", str(script), *arguments])
        elif tool == "cbindgen":
            executable = os.environ.get("AROS_CBINDGEN_EXECUTABLE", "")
            if not Path(executable).is_absolute():
                fail("no host cbindgen available")
            found = run([executable, "--version"]).decode().strip()
            if found != f"cbindgen {version}":
                fail(f"expected cbindgen {version}, found {found}")
            data = run([executable, *arguments])
        else:
            fail(f"unsupported tool {tool!r}")
        if stdout or tool == "text":
            staged[0].write_bytes(data)

        for product, path in zip(products, staged):
            if path.is_symlink() or not path.is_file() or not path.stat().st_size:
                fail(f"generator did not create {product}")
        for product, path in zip(products[1:], staged[1:]):
            destination = product_path(build_root, product)
            destination.parent.mkdir(parents=True, exist_ok=True)
            os.replace(path, destination)
        sys.stdout.buffer.write(staged[0].read_bytes())
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
