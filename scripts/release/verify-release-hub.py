#!/usr/bin/env python3
"""Check, without publishing, that release-hub will accept an aros-tools release.

The channel requests run after the GitHub release is public. A hub that no
longer declares this project the way it is built is therefore found here first.
"""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

SPEC = importlib.util.spec_from_file_location(
    "central_apt_contract", Path(__file__).with_name("central-apt-contract.py"))
assert SPEC is not None and SPEC.loader is not None
central = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(central)

PRODUCER = {
    "source_repo": "metaneutrons/aros-tools",
    "release_workflow": ".github/workflows/release.yml",
    "built_from": "tag",
    "tag_prefix": "v",
}
CHANNELS = {
    "homebrew": {**PRODUCER, "formula": "aros-tools", "archives": 3},
    "aur": {**PRODUCER, "package": "aros-tools-bin", "archives": 2},
}
SIZE_LIMIT = 1024 * 1024


class HubError(Exception):
    """The hub cannot be trusted with this release."""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise HubError(message)


def api(*arguments: str) -> str:
    try:
        result = subprocess.run(["gh", "api", *arguments], capture_output=True, text=True, timeout=60)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise HubError(f"cannot query the hub: {type(error).__name__}") from error
    # The endpoint is named, the response body and the token are not.
    require(result.returncode == 0, f"hub request failed: {arguments[-1]}")
    require(len(result.stdout) <= SIZE_LIMIT, f"hub response is oversized: {arguments[-1]}")
    return result.stdout


def validate_channel(name: str, manifest: dict) -> None:
    projects = manifest.get("projects")
    require(isinstance(projects, list), f"{name}: the hub declares no projects")
    ours = [item for item in projects if isinstance(item, dict) and item.get("name") == "aros-tools"]
    require(len(ours) == 1, f"{name}: the hub does not declare aros-tools exactly once")
    for field, expected in CHANNELS[name].items():
        actual = ours[0].get(field)
        require(type(actual) is type(expected) and actual == expected,
                f"{name}: {field} differs from what this repository releases")


def main() -> None:
    require(bool(os.environ.get("GH_TOKEN")), "a scoped release-hub token is required")
    contract = central.apt.load_contract()
    base = f"repos/{contract['repository']}"
    branch = json.loads(api(f"{base}/branches/main"))
    require(branch.get("name") == "main" and branch.get("protected") is True,
            "release-hub main must be protected")
    head = branch["commit"]["sha"]
    require(re.fullmatch(r"[0-9a-f]{40}", head) is not None, "release-hub main has no commit")

    def manifest(path: str) -> dict:
        return tomllib.loads(api("-H", "Accept: application/vnd.github.raw+json",
                                 f"{base}/contents/{path}?ref={head}"))

    central.validate(manifest(f"domains/{contract['domain']}/manifest.toml"), contract)
    for name in CHANNELS:
        validate_channel(name, manifest(f"channels/{name}.toml"))
    for workflow in (contract["workflow"], "publish-homebrew.yml", "publish-aur.yml"):
        state = json.loads(api(f"{base}/actions/workflows/{workflow}"))
        require(state.get("state") == "active" and state.get("path") == f".github/workflows/{workflow}",
                f"{workflow} is not active at its expected path")
    print(f"release-hub accepts aros-tools on every channel at {head}")


if __name__ == "__main__":
    try:
        main()
    except (HubError, central.apt.VerificationError, OSError, KeyError, TypeError, ValueError) as error:
        print(f"::error::AP7252 {error}", file=sys.stderr)
        sys.exit(1)
