#!/usr/bin/env python3
"""Runs one generator command that the transpiler read from a port recipe.

The command writes into a private staging directory. Every declared product is
then published atomically, so a failed generator leaves the previous files in
place. The first product goes to standard output, where the caller expects it.

usage: SOURCE_ROOT BUILD_ROOT SCRIPT OUTPUT [--python-path=DIR]...
       [--tool-version=VERSION] [--env=NAME=VALUE]...
       [--insert=TEXT%nLINES]... [--tree=DIR]... [--stdout]
       python|sh|cbindgen|flex|bison|printf|copy|text ARGUMENT...

`@PRODUCT@/PATH` in an argument is PATH below the staging directory.
`--insert` puts LINES before every line of the only product that contains TEXT.
`^` and `$` tie TEXT to the start and the end of the line.
`--tree` names a directory whose files the command makes beside its products.
`@PYTHON@` is the interpreter running this driver, `@AWK@` the host's awk.
"""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
import re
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


def printf(arguments: list[str]) -> bytes:
    """Formats like printf(1), with `%n`, `%t` and `%b` for its escapes."""
    escapes = {"%n": "\n", "%t": "\t", "%b": "\\", "%%": "%"}
    values = iter(arguments[1:])
    text = re.sub(
        r"%[sntb%]",
        lambda match: escapes[match[0]] if match[0] in escapes else next(values, ""),
        arguments[0],
    )
    if next(values, None) is not None:
        fail("printf has more arguments than its format uses")
    return text.encode("utf-8")


def insert(path: Path, instruction: str) -> None:
    """Inserts lines before each matching line, like sed's `/TEXT/i LINES`."""
    pattern, _, lines = printf([instruction]).decode("utf-8").partition("\n")
    start, end = pattern.startswith("^"), pattern.endswith("$")
    text = pattern[start:len(pattern) - end]
    match = re.compile(("^" if start else "") + re.escape(text) + ("$" if end else ""))
    result = []
    for line in path.read_text(encoding="utf-8").split("\n"):
        if match.search(line):
            result.append(lines)
        result.append(line)
    path.write_text("\n".join(result), encoding="utf-8")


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
    variables = {}
    insertions = []
    trees = []
    version = None
    stdout = False
    while arguments and arguments[0].startswith("--"):
        option, _, value = arguments.pop(0).partition("=")
        if option == "--python-path":
            python_path.append(value)
        elif option == "--tool-version":
            version = value
        elif option == "--env":
            name, _, value = value.partition("=")
            variables[name] = value
        elif option == "--insert":
            insertions.append(value)
        elif option == "--tree":
            trees.append(value)
        elif option == "--stdout":
            stdout = True
        else:
            fail(f"unknown option {option}")
    if not arguments:
        fail("missing tool")
    tool = arguments.pop(0)
    if stdout and len(products) != 1:
        fail("standard output is exactly one product")
    if insertions and len(products) != 1:
        fail("lines are inserted into exactly one product")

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
    if "@AWK@" in variables.values():
        # Configure prefers GNU awk as well. Some scripts need it.
        awk = shutil.which("gawk") or shutil.which("awk") or fail("no host awk available")
        variables = {n: awk if v == "@AWK@" else v for n, v in variables.items()}
    environment.update(variables)

    def host_tool(name: str) -> str:
        executable = os.environ.get(f"AROS_{name.upper()}_EXECUTABLE", "")
        if not Path(executable).is_absolute():
            fail(f"no host {name} available")
        return executable

    def run(command: list[str], directory: Path = source_root) -> bytes:
        result = subprocess.run(
            command, cwd=directory, env=environment, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
        if result.returncode != 0:
            sys.stderr.buffer.write(result.stderr)
            fail(f"generator exited with status {result.returncode}: {command[0]}")
        return result.stdout

    try:
        arguments = [
            sys.executable if argument == "@PYTHON@"
            # Flex and Bison write the output name into their products, so they
            # run in the staging directory and get relative names.
            else argument.replace(MARKER, "" if tool in {"flex", "bison"} else f"{work}/")
            for argument in arguments
        ]
        if tool == "text":
            data = (" ".join(arguments) + "\n").encode("utf-8")
        elif tool == "python":
            data = run([sys.executable, "-B", str(script), *arguments])
        elif tool == "sh":
            data = run(["/bin/sh", str(script), *arguments])
        elif tool == "flex":
            data = run([host_tool(tool), *arguments], work)
        elif tool == "bison":
            # `#line` directives would name the staging directory.
            data = run([host_tool(tool), "--no-lines", *arguments], work)
        elif tool == "printf":
            data = printf(arguments)
        elif tool == "copy":
            data = Path(arguments[0]).read_bytes()
        elif tool == "cbindgen":
            executable = host_tool(tool)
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
        for instruction in insertions:
            insert(staged[0], instruction)
        for tree in trees:
            path = product_path(work, tree)
            if not path.is_dir() or not any(path.iterdir()):
                fail(f"generator did not create {tree}")
            destination = product_path(build_root, tree)
            shutil.rmtree(destination, ignore_errors=True)
            destination.parent.mkdir(parents=True, exist_ok=True)
            os.replace(path, destination)
        for product, path in zip(products[1:], staged[1:]):
            destination = product_path(build_root, product)
            destination.parent.mkdir(parents=True, exist_ok=True)
            os.replace(path, destination)
        sys.stdout.buffer.write(staged[0].read_bytes())
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
