#!/usr/bin/env python3
"""Offline contracts for Homebrew qualification and the release-hub requests."""

import json
import hashlib
import importlib.util
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]

class WorkflowPolicy(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="aros-homebrew-policy-")
        self.addCleanup(self.tmp.cleanup)
        self.work = Path(self.tmp.name)
        shutil.copytree(ROOT / ".github", self.work / ".github")
        policy_root = self.work / "scripts/release"
        policy_root.mkdir(parents=True)
        self.matrix_policy = policy_root / "homebrew-qualification.json"
        shutil.copyfile(ROOT / "scripts/release/homebrew-qualification.json", self.matrix_policy)
        self.publish = self.work / ".github/workflows/publish-ecosystem.yml"

    def check(self, marker=None):
        result = subprocess.run(["bash", str(ROOT / "scripts/release/check-actions-policy.sh"), str(self.work)],
                                capture_output=True, text=True, timeout=10)
        if marker:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(marker, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)

    def replace(self, path, old, new):
        source = path.read_text()
        self.assertIn(old, source)
        path.write_text(source.replace(old, new))

    def test_valid(self):
        self.check()

    def replace_in_job(self, job, old, new):
        source = self.publish.read_text()
        prefix, block = source.split(f"\n  {job}:\n", 1)
        self.assertIn(old, block)
        self.publish.write_text(f"{prefix}\n  {job}:\n" + block.replace(old, new, 1))

    def test_channel_credentials_stay_in_the_hub(self):
        original = self.publish.read_text()
        for secret in ("HOMEBREW_TAP_TOKEN", "HOMEBREW_APP_PRIVATE_KEY", "AUR_SSH_PRIVATE_KEY"):
            with self.subTest(secret=secret):
                self.publish.write_text(original + "\n# ${{ secrets." + secret + " }}\n")
                self.check("channel credentials belong to release-hub")

    def test_unpinned_hub_action(self):
        source = self.publish.read_text()
        self.publish.write_text(re.sub(r"release-hub/request@[0-9a-f]{40}", "release-hub/request@main", source))
        self.check("external action is not pinned")

    def test_every_request_is_ordered_bound_and_guarded(self):
        original = self.publish.read_text()
        for job, dependency in (("apt", "recovery"), ("homebrew", "apt-install"), ("aur", "homebrew")):
            for old, new, marker in (
                (f"needs: {dependency}\n", "needs: other\n", f"must wait for exactly {dependency}"),
                (f"needs: {dependency}\n", f"needs: {dependency}\n    if: always()\n", "must not bypass"),
                ("environment: apt-archive-publication", "environment: release", "isolated environment"),
                (f"channel: {job}\n", "channel: crates\n", f"omits channel: {job}"),
                ("project: aros-tools\n", "project: pfs3\n", "omits project: aros-tools"),
                (".immutable == true", "true", "without first checking .immutable == true"),
                ("--mode identity", "--mode governance", "without first checking scripts/release/verify-release-ref.sh"),
            ):
                with self.subTest(job=job, old=old, new=new):
                    self.replace_in_job(job, old, new)
                    self.check(marker)
                    self.publish.write_text(original)

    def test_hub_contracts_are_checked_before_publication(self):
        release = self.work / ".github/workflows/release.yml"
        self.replace(release, "python3 scripts/release/verify-release-hub.py", "true")
        self.check("release-hub contracts are not verified")

    def test_apple_silicon_runner_identity_cannot_drift(self):
        self.replace(self.matrix_policy, '"runner": "macos-15"', '"runner": "macos-14"')
        self.check("three genuine native release hosts")

    def test_dynamic_matrix_cannot_be_bypassed(self):
        release = self.work / ".github/workflows/release.yml"
        self.replace(release, "fromJSON(needs.metadata.outputs.homebrew_matrix)", "fromJSON('{}')")
        self.check("only the validated dynamic matrix")

    def test_missing_coverage_output_is_rejected(self):
        release = self.work / ".github/workflows/release.yml"
        self.replace(release, "steps.homebrew-policy.outputs.coverage", "steps.metadata.outputs.coverage")
        self.check("Homebrew release matrix policy")

    def test_no_release_gate_may_accept_partial_coverage(self):
        release = self.work / ".github/workflows/release.yml"
        original = release.read_text()
        for job in ("release-config-preflight", "channel-preflight", "publish"):
            with self.subTest(job=job):
                prefix, block = original.split(f"  {job}:\n", 1)
                release.write_text(prefix + f"  {job}:\n" + block.replace(
                    "needs.metadata.outputs.homebrew_coverage == 'release-hosts' &&", "true &&", 1))
                self.check("must require full successful Homebrew coverage")
        release.write_text(original)

    def test_policy_cannot_use_a_forged_pr_event(self):
        release = self.work / ".github/workflows/release.yml"
        self.replace(release, '--event "$GITHUB_EVENT_NAME"', '--event pull_request')
        self.check("Homebrew release matrix policy")

    def test_homebrew_cannot_continue_on_error(self):
        release = self.work / ".github/workflows/release.yml"
        self.replace(release, "  homebrew:\n", "  homebrew:\n    continue-on-error: true\n")
        self.check("must not suppress failure")

    def test_missing_native_identity_proof(self):
        release = self.work / ".github/workflows/release.yml"
        for mode in ("host", "installed"):
            original = release.read_text()
            self.replace(release, f"verify-homebrew-install.py {mode}", "true")
            self.check("Homebrew install qualification omits")
            release.write_text(original)


class NativeInstallation(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location(
            "verify_brew_install", ROOT / "scripts/release/verify-homebrew-install.py")
        cls.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.module)

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="aros-brew-native-")
        self.addCleanup(self.tmp.cleanup)
        self.work = Path(self.tmp.name)
        self.prefix = self.work / "installed"
        (self.prefix / "bin").mkdir(parents=True)
        self.manifest_path = self.work / "manifest.json"
        self.target = "aarch64-apple-darwin"
        self.prepare(self.target)

    def prepare(self, target):
        header = bytearray(32)
        arm = target.startswith("aarch64")
        if target.endswith("apple-darwin"):
            header[:4] = b"\xcf\xfa\xed\xfe"
            struct.pack_into("<I", header, 4, 0x0100000C if arm else 0x01000007)
            struct.pack_into("<I", header, 12, 2)
        else:
            header[:7] = b"\x7fELF\x02\x01\x01"
            struct.pack_into("<HH", header, 16, 3, 183 if arm else 62)
        self.manifest = dict(schema=1, package="aros-tools", version="0.1.0", target=target,
                             archive=f"aros-tools-v0.1.0-{target}.tar.gz", files=[])
        for name in sorted(self.module.BINARY_NAMES):
            payload = bytes(header) + name.encode()
            path = self.prefix / "bin" / name
            path.write_bytes(payload)
            path.chmod(0o755)
            self.manifest["files"].append(dict(path=f"bin/{name}", size=len(payload),
                                               sha256=hashlib.sha256(payload).hexdigest()))

    def check(self, marker=None, target=None):
        self.manifest_path.write_text(json.dumps(self.manifest))
        if marker:
            with self.assertRaisesRegex(self.module.QualificationError, marker):
                self.module.check_install(self.manifest_path, self.prefix, target or self.target, "0.1.0")
        else:
            self.module.check_install(self.manifest_path, self.prefix, target or self.target, "0.1.0")

    def test_three_native_release_hosts_and_wrong_mappings(self):
        for target, host in self.module.HOSTS.items():
            with self.subTest(target=target):
                self.module.check_host(target, *host)
                for other in self.module.HOSTS.values():
                    if other != host:
                        with self.assertRaisesRegex(self.module.QualificationError, "AP7320"):
                            self.module.check_host(target, *other)
                with self.assertRaisesRegex(self.module.QualificationError, "AP7320"):
                    self.module.check_host(target, *host, translated=True)

    def test_binary_inventory_tracks_canonical_rust_contract(self):
        source = (ROOT / "crates/aros-release/src/archive.rs").read_text()
        names = re.search(r'pub const BINARIES:.*?= &\[(.*?)\];', source, re.S).group(1)
        self.assertEqual(set(re.findall(r'"([^"]+)"', names)), self.module.BINARY_NAMES)

    def test_three_release_payload_formats(self):
        for target in self.module.HOSTS:
            with self.subTest(target=target):
                self.prepare(target)
                self.check(target=target)

    def test_wrong_manifest_identity(self):
        for field, value in (("schema", 2), ("target", "aarch64-unknown-linux-gnu"),
                             ("version", "0.1.1"), ("archive", "other.tar.gz")):
            with self.subTest(field=field):
                previous = self.manifest[field]
                self.manifest[field] = value
                self.check("AP7321")
                self.manifest[field] = previous

    def test_linux_payload_even_with_matching_digest_is_not_macos_arm(self):
        self.prepare("aarch64-unknown-linux-gnu")
        self.manifest.update(target=self.target, archive=f"aros-tools-v0.1.0-{self.target}.tar.gz")
        self.check("not native")

    def test_altered_installed_bytes(self):
        binary = self.prefix / "bin/aros"
        binary.write_bytes(binary.read_bytes()[:-1] + b"!")
        self.check("installed bytes differ")

    def test_symlink_and_nonexecutable_rejected(self):
        binary = self.prefix / "bin/aros"
        binary.chmod(0o644)
        self.check("executable mode")
        binary.rename(self.work / "actual-aros")
        binary.symlink_to(self.work / "actual-aros")
        self.check("file type")

    def test_extra_installed_binary(self):
        (self.prefix / "bin/extra").write_text("not in the release")
        self.check("unexpected inventory")

    def test_duplicate_or_traversing_manifest_entry(self):
        self.manifest["files"].append(self.manifest["files"][0])
        self.check("binary inventory")
        self.manifest["files"].pop()
        self.manifest["files"][0]["path"] = "bin/../../escape"
        self.check("binary inventory")


if __name__ == "__main__":
    unittest.main()
