#!/usr/bin/env python3
"""Offline tests of the read-only release-hub preflight and its manifest boundary."""

from __future__ import annotations

import copy
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("release_hub", SCRIPTS / "verify-release-hub.py")
assert SPEC is not None and SPEC.loader is not None
hub = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hub)
contract_module = hub.central
SHA = "a" * 40
BASE = "repos/metaneutrons/release-hub"

# Inert public input, intentionally independent of the publication implementation.
MANIFEST = '''[domain]
layout = "shared-root-v1"
host = "deb.metaneutrons.cc"
base_url = "https://deb.metaneutrons.cc"
origin = "metaneutrons"
keyring_package = "metaneutrons-archive-keyring"
keyring_file = "/usr/share/keyrings/metaneutrons-archive-keyring.pgp"
[signing]
primary_fingerprint = "1B7B79417383648BBFBE282E01AB8296EF0FCD76"
signing_subkey = "A0C21782FC507CCBD666F3ED242072FEC8BE54A4" # gitleaks:allow -- public OpenPGP fingerprint, not a credential
[release]
suite = "rolling"
codename = "rolling"
components = ["main"]
architectures = ["amd64", "arm64"]
acquire_by_hash = true
valid_until_days = 180
[[projects]]
name = "aros-tools"
source_repo = "metaneutrons/aros-tools"
packages = ["aros-tools"]
keep_versions = 5
'''
PROJECT = '''[[projects]]
name = "aros-tools"
source_repo = "metaneutrons/aros-tools"
release_workflow = ".github/workflows/release.yml"
built_from = "tag"
tag_prefix = "v"
'''
HOMEBREW = PROJECT + 'formula = "aros-tools"\narchives = 3\n'
AUR = PROJECT + 'package = "aros-tools-bin"\narchives = 2\n'

FAKE_GH = f"""#!{sys.executable}
import json, os, sys
from pathlib import Path
root = Path(os.environ["AROS_HUB_FIXTURE"])
arguments = sys.argv[1:]
with (root / "calls").open("a") as stream:
    stream.write(json.dumps(arguments) + "\\n")
answers = json.loads((root / "answers.json").read_text())
if arguments[0] != "api" or arguments[-1] not in answers:
    print("simulated failure " + os.environ["GH_TOKEN"], file=sys.stderr)
    sys.exit(1)
answer = answers[arguments[-1]]
print(answer if isinstance(answer, str) else json.dumps(answer))
"""


class HubPreflightTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="aros-release-hub-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "gh").write_text(FAKE_GH)
        (self.root / "gh").chmod(0o755)
        self.environment = dict(os.environ, PATH=str(self.root) + os.pathsep + os.environ["PATH"],
                                GH_TOKEN="disposable-test-only", AROS_HUB_FIXTURE=str(self.root))
        self.answers = {
            f"{BASE}/branches/main": {"name": "main", "protected": True, "commit": {"sha": SHA}},
            f"{BASE}/contents/domains/metaneutrons.cc/manifest.toml?ref={SHA}": MANIFEST,
            f"{BASE}/contents/channels/homebrew.toml?ref={SHA}": HOMEBREW,
            f"{BASE}/contents/channels/aur.toml?ref={SHA}": AUR,
        }
        for name in ("publish.yml", "publish-homebrew.yml", "publish-aur.yml"):
            self.answers[f"{BASE}/actions/workflows/{name}"] = {
                "state": "active", "path": f".github/workflows/{name}"}

    def check(self, error=None):
        (self.root / "answers.json").write_text(json.dumps(self.answers))
        result = subprocess.run([sys.executable, str(SCRIPTS / "verify-release-hub.py")],
                                env=self.environment, capture_output=True, text=True, timeout=30)
        self.assertNotIn("disposable-test-only", result.stdout + result.stderr)
        if error is None:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertEqual(result.returncode, 1, result.stdout)
            self.assertIn("AP7252", result.stderr)
            self.assertIn(error, result.stderr)

    def test_accepted_hub_is_only_read(self):
        self.check()
        for line in (self.root / "calls").read_text().splitlines():
            for option in ("-X", "--method", "-f", "-F", "--input"):
                self.assertNotIn(option, json.loads(line))

    def test_missing_token(self):
        self.environment.pop("GH_TOKEN")
        self.check("token is required")
        self.assertFalse((self.root / "calls").exists())

    def test_unprotected_branch(self):
        self.answers[f"{BASE}/branches/main"]["protected"] = False
        self.check("must be protected")

    def test_every_endpoint_is_required(self):
        for endpoint in list(self.answers):
            with self.subTest(endpoint=endpoint):
                answer = self.answers.pop(endpoint)
                self.check("hub request failed")
                self.answers[endpoint] = answer

    def test_archive_contract_drift(self):
        self.answers[f"{BASE}/contents/domains/metaneutrons.cc/manifest.toml?ref={SHA}"] = \
            MANIFEST.replace('suite = "rolling"', 'suite = "wrong"')
        self.check("release.suite differs")

    def test_inactive_or_moved_workflow(self):
        for name in ("publish.yml", "publish-homebrew.yml", "publish-aur.yml"):
            for change in ({"state": "disabled_manually"}, {"path": ".github/workflows/other.yml"}):
                with self.subTest(workflow=name, change=change):
                    endpoint = f"{BASE}/actions/workflows/{name}"
                    answer = dict(self.answers[endpoint])
                    self.answers[endpoint].update(change)
                    self.check("not active at its expected path")
                    self.answers[endpoint] = answer

    def test_channel_entry_must_match_field_by_field(self):
        for name, text in (("homebrew", HOMEBREW), ("aur", AUR)):
            entry = hub.tomllib.loads(text)["projects"][0]
            hub.validate_channel(name, {"projects": [entry]})
            for field in hub.CHANNELS[name]:
                with self.subTest(channel=name, field=field), self.assertRaisesRegex(hub.HubError, field):
                    hub.validate_channel(name, {"projects": [dict(entry, **{field: "other"})]})
            for projects in (None, [], [entry, entry]):
                with self.subTest(channel=name, projects=projects), self.assertRaises(hub.HubError):
                    hub.validate_channel(name, {"projects": projects})


class CentralManifestTests(unittest.TestCase):
    def setUp(self):
        self.manifest = contract_module.tomllib.loads(MANIFEST)
        self.contract = contract_module.apt.load_contract()

    def test_canonical_manifest(self):
        contract_module.validate(self.manifest, self.contract)

    def test_malformed_table_types_are_rejected(self):
        for section in ("domain", "signing", "release", "projects"):
            with self.subTest(section=section):
                changed = copy.deepcopy(self.manifest)
                changed[section] = "not a table"
                with self.assertRaises(contract_module.apt.VerificationError):
                    contract_module.validate(changed, self.contract)

    def test_each_identity_field_is_enforced(self):
        for section in ("domain", "signing", "release"):
            for field in self.manifest[section]:
                with self.subTest(section=section, field=field):
                    changed = copy.deepcopy(self.manifest)
                    changed[section][field] = None
                    with self.assertRaises(contract_module.apt.VerificationError):
                        contract_module.validate(changed, self.contract)

    def test_project_selection_and_retention_are_enforced(self):
        for field in self.manifest["projects"][0]:
            with self.subTest(field=field):
                changed = copy.deepcopy(self.manifest)
                changed["projects"][0][field] = None
                with self.assertRaises(contract_module.apt.VerificationError):
                    contract_module.validate(changed, self.contract)
        self.manifest["projects"] *= 2
        with self.assertRaises(contract_module.apt.VerificationError):
            contract_module.validate(self.manifest, self.contract)


if __name__ == "__main__":
    unittest.main()
