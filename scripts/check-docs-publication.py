#!/usr/bin/env python3
"""Validate the public documentation routing and staged asset boundary."""

from __future__ import annotations

import argparse
import json
import stat
from pathlib import Path


EXPECTED_CONFIGURATION = {
    "$schema": "https://openapi.vercel.sh/vercel.json",
    "framework": None,
    "installCommand": "",
    "buildCommand": "",
    "outputDirectory": "worker-dist",
    "trailingSlash": True,
}


def fail(message: str) -> None:
    raise SystemExit(f"error: {message}")


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--configuration", type=Path, required=True)
    parser.add_argument("--assets", type=Path, required=True)
    return parser.parse_args()


def validate_configuration(path: Path) -> None:
    try:
        configuration = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        fail(f"cannot read strict JSON Vercel configuration {path}: {error}")
    if configuration != EXPECTED_CONFIGURATION:
        fail("Vercel configuration differs from the static-only contract")


def validate_assets(root: Path) -> None:
    try:
        root_status = root.lstat()
    except OSError as error:
        fail(f"cannot inspect publication root {root}: {error}")
    if not stat.S_ISDIR(root_status.st_mode) or root.is_symlink():
        fail(f"publication root is not a real directory: {root}")

    entries = sorted(root.iterdir(), key=lambda entry: entry.name)
    if [entry.name for entry in entries] != ["404.html", "aros-tools"]:
        fail("publication root must contain only 404.html and the aros-tools prefix")
    root_404 = entries[0]
    if root_404.is_symlink() or not stat.S_ISREG(root_404.lstat().st_mode):
        fail("publication root 404.html is not a regular file")
    prefix = entries[1]
    required = {prefix / "index.html", prefix / "404.html"}
    files: set[Path] = set()
    pending = [prefix]
    while pending:
        directory = pending.pop()
        for entry in directory.iterdir():
            status = entry.lstat()
            if entry.is_symlink():
                fail(f"publication asset tree contains a symbolic link: {entry}")
            if stat.S_ISDIR(status.st_mode):
                pending.append(entry)
            elif stat.S_ISREG(status.st_mode):
                files.add(entry)
            else:
                fail(f"publication asset tree contains a non-regular entry: {entry}")
    if not required.issubset(files):
        fail("publication asset tree lacks index.html or 404.html")
    if root_404.read_bytes() != (prefix / "404.html").read_bytes():
        fail("publication root 404.html differs from /aros-tools/404.html")
    if prefix / "CNAME" in files:
        fail("publication asset tree contains the retired GitHub Pages CNAME")
    if not files:
        fail("publication asset tree is empty")
    print(f"validated {len(files)} regular documentation assets below /aros-tools/")


def main() -> None:
    arguments = parse_arguments()
    try:
        validate_configuration(arguments.configuration)
        validate_assets(arguments.assets)
    except (OSError, UnicodeError) as error:
        fail(f"cannot validate documentation publication contract: {error}")


if __name__ == "__main__":
    main()
