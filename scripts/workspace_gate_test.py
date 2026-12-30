"""Exercise canonical gate routing with inert tools, not product qualification."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import unittest


ROOT = Path(__file__).resolve().parents[1]


class WorkspaceGateTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.repo = self.root / "tools"
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.log = self.root / "calls.jsonl"
        self.source = self.root / "source"
        self.source.mkdir()
        # The fake build writes a CLI fixture. Never inherit a real Cargo tree.
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("AROS_", "GIT_")) and key != "CARGO_TARGET_DIR"}
        self.env.update({"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull})
        self.git("init", "--quiet")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "-c", "core.hooksPath=/dev/null", "commit", "--allow-empty", "-qm", "fixture")
        self.commit = self.git("rev-parse", "HEAD").stdout.strip()
        self.write("contracts/aros-source-v1.toml", f'[source]\ncommit = "{self.commit}"\n')
        self.gate = self.write(
            "scripts/check-workspace.sh",
            (ROOT / "scripts/check-workspace.sh").read_text(),
        )
        self.fixtures = self.repo / "crates/aros-cmake-engine/engine/tests"
        self.fixtures.mkdir(parents=True)
        for name in ("AhiBuildTest.cmake", "GrubBuildTest.cmake", "NewTest.cmake"):
            (self.fixtures / name).write_text("# inert routing fixture\n")
        self.package_fixtures = self.fixtures / "package-qualified"
        self.package_fixtures.mkdir()
        (self.package_fixtures / "LiteralGnuCompilerRoleTest.cmake").write_text(
            "# inert package-qualified routing fixture\n"
        )
        # Quality policy is independently tested by its actual fixtures. These
        # inert commands prove mode routing without invoking compilers/network.
        for name in ("check-development-runtimes.py", "check-environment-contract.py"):
            self.write("scripts/" + name, "pass\n")
        self.write("scripts/hooks/test-check-staged.py", "pass\n")
        self.write("scripts/inert_test.py", "import unittest\nclass Fixture(unittest.TestCase):\n    def test_inert(self):\n        self.assertTrue(True)\n")
        for name in ("check-architecture.sh", "release/check-actions-policy.sh",
                     "release/verify-apt-workflow-contract.sh", "release/test-governance-policy.sh",
                     "release/test-finalize-release-please.sh", "release/test-release-policy.sh"):
            self.write("scripts/" + name, "#!/bin/sh\nexit 0\n", executable=True)
        for name in ("test-homebrew-app.py", "test-homebrew-matrix.py", "test-release-please-app.py"):
            self.write("scripts/release/" + name,
                       f"#!{sys.executable}\n", executable=True)
        (self.repo / "docs-site").mkdir()
        self.write("scripts/check-doc-links.py", "pass\n")
        self.write(
            "scripts/check-docs-audit.py",
            "import json, pathlib, sys\n"
            f"root = pathlib.Path({str(self.root)!r})\n"
            "with (root / 'calls.jsonl').open('a') as stream:\n"
            "    stream.write(json.dumps(['check-docs-audit', *sys.argv]) + '\\n')\n"
            "if (root / 'fail-docs-audit').exists():\n"
            "    sys.exit(31)\n",
        )
        self.write(
            "scripts/check-gnu-package-fixture.py",
            "import json, os, pathlib\n"
            f"root = pathlib.Path({str(self.root)!r})\n"
            "with (root / 'calls.jsonl').open('a') as stream:\n"
            "    stream.write(json.dumps(['check-gnu-package-fixture', "
            "os.environ.get('AROS_TEST_SOURCE_ROOT'), "
            "os.environ.get('AROS_TEST_GNU_SOURCE_PRESET'), "
            "os.environ.get('AROS_TEST_GNU_TOOLCHAIN_ROOT'), "
            "os.environ.get('AROS_TEST_AROS')]) + '\\n')\n",
        )
        program = f'''#!{sys.executable}
import json
import os
from pathlib import Path
import sys
root = Path({str(self.root)!r})
name = Path(sys.argv[0]).name
with (root / "calls.jsonl").open("a") as stream:
    stream.write(json.dumps([name, *sys.argv[1:]]) + "\\n")
if name in ("cargo", "cmake"):
    with (root / "sources.jsonl").open("a") as stream:
        stream.write(json.dumps({{"tool": name,
            "args": sys.argv[1:],
            "current": os.environ.get("AROS_TEST_SOURCE_ROOT"),
            "mesa26": os.environ.get("AROS_TEST_MESA26_SOURCE_ROOT"),
            "sdk_cli": os.environ.get("AROS_TEST_SDK_MATRIX_CLI")}}) + "\\n")
if name == "uname":
    linux = (root / "linux").exists()
    print(("Linux" if linux else "Darwin") if sys.argv[1:] == ["-s"] else ("x86_64" if linux else "arm64"))
if name == "cargo" and sys.argv[1:] == ["build", "--workspace", "--all-features", "--locked", "--bins"]:
    (Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug").mkdir(parents=True, exist_ok=True)
if (name == "cargo" and sys.argv[1:2] == ["build"]
        and "-p" in sys.argv and sys.argv[sys.argv.index("-p") + 1] == "aros-cli"
        and "--bin" in sys.argv and sys.argv[sys.argv.index("--bin") + 1] == "aros"):
    if (root / "fail-rust-build").exists():
        sys.exit(23)
    target_root = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    if not target_root.is_absolute():
        target_root = Path.cwd() / target_root
    cli = target_root / "debug" / "aros"
    cli.parent.mkdir(parents=True, exist_ok=True)
    cli.write_text("#!/bin/sh\\nexit 0\\n")
    cli.chmod(0o755)
if name == "cargo" and sys.argv[1:2] == ["test"] and (root / "fail-rust").exists():
    sys.exit(23)
if name == "cmake" and (root / "fail-engine").exists():
    sys.exit(29)
'''
        # Real git validates the clean source identity. Real Python executes
        # the gate's TOML parser and unittest discovery; only external tooling
        # and the platform selector are inert here.
        for name in ("cargo", "cmake", "clang", "ninja", "uname", "node", "npm",
                     "actionlint", "shellcheck", "ar", "curl", "dpkg-deb", "gpg",
                     "gpgconf", "gpgv", "jq", "rustc", "sha256sum"):
            path = self.bin / name
            path.write_text(program)
            path.chmod(0o755)
        self.env["PATH"] = str(self.bin) + os.pathsep + os.environ["PATH"]

    def write(self, name, text, executable=False):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        if executable:
            path.chmod(0o755)
        return path

    def git(self, *args):
        return subprocess.run(["git", "-C", str(self.source), *args],
                              env=self.env, check=True, capture_output=True, text=True, timeout=30)

    def run_gate(self, *args, source=False, extra_env=None):
        self.log.unlink(missing_ok=True)
        (self.root / "sources.jsonl").unlink(missing_ok=True)
        env = {**self.env}
        env.update(extra_env or {})
        if source:
            env["AROS_TEST_SOURCE_ROOT"] = str(self.source)
            env["AROS_TEST_MESA26_SOURCE_ROOT"] = str(self.source)
        return subprocess.run(["bash", str(self.gate), *args], cwd=self.root,
                              env=env, capture_output=True, text=True, timeout=30)

    def calls(self, name):
        records = [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []
        return [record[1:] for record in records if record[0] == name]

    def assert_ok(self, result):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_default_runs_quality_and_portable_not_products_or_docs(self):
        result = self.run_gate()
        self.assert_ok(result)
        self.assertIn(["fmt", "--all", "--", "--check"], self.calls("cargo"))
        self.assertTrue(any("--exclude" in args for args in self.calls("cargo")))
        self.assertFalse(self.calls("cmake"))
        self.assertFalse(self.calls("npm"))
        self.assertFalse(self.calls("check-docs-audit"))
        self.assertIn("were not executed", result.stdout)

    SERIAL_UNIT_CALLS = [
        ["test", "--locked", "-p", "aros-common", "--all-features", "--lib",
         "--", "--test-threads=1"],
        ["test", "--locked", "-p", "aros-toolchain", "--all-features", "--lib",
         "--", "--test-threads=1"],
        ["test", "--locked", "-p", "aros-cli", "--all-features", "--bin", "aros",
         "--", "--test-threads=1"],
    ]
    SERIAL_PACKAGES = ("aros-common", "aros-toolchain", "aros-cli")
    INTEGRATION_CALL = [
        "test", "--locked", "-p", "aros-common", "-p", "aros-toolchain", "-p", "aros-cli",
        "--all-features", "--test", "*",
    ]
    SDK_CLI_BUILD_CALL = [
        "build", "--locked", "-p", "aros-cli", "--all-features", "--bin", "aros",
    ]

    def test_source_stage_keeps_exact_rust_suite_without_cmake(self):
        result = self.run_gate("source-test", source=True)
        self.assert_ok(result)
        # Three unit-test binaries are excluded from the workspace run and
        # replayed serially, because a spawned child inherits the advisory-lock
        # descriptors their sibling tests hold. The integration targets stay
        # parallel and are selected by glob, so a newly added one cannot be
        # silently dropped. See run_lock_binaries_serially in check-workspace.sh.
        self.assertEqual(
            self.calls("cargo"),
            [
                ["build", "--workspace", "--all-features", "--locked", "--bins"],
                ["test", "--workspace", "--all-features", "--locked",
                 "--exclude", "aros-common", "--exclude", "aros-toolchain",
                 "--exclude", "aros-cli"],
                self.SDK_CLI_BUILD_CALL,
                *self.SERIAL_UNIT_CALLS,
                self.INTEGRATION_CALL,
            ],
        )
        self.assertFalse(self.calls("cmake"))
        self.assertIn("explicit test/all", result.stdout)

    def test_portable_stage_contains_every_lock_binary_serially(self):
        result = self.run_gate("portable-test")
        self.assert_ok(result)
        calls = self.calls("cargo")
        self.assertIn(self.SDK_CLI_BUILD_CALL, calls)
        for expected in self.SERIAL_UNIT_CALLS:
            self.assertIn(expected, calls)
        self.assertIn(self.INTEGRATION_CALL, calls)
        # The workspace pass must not run any of them a second time in parallel.
        workspace = [args for args in calls if "--workspace" in args]
        self.assertTrue(workspace)
        for args in workspace:
            for package in self.SERIAL_PACKAGES:
                self.assertIn(package, args)

    def test_sdk_matrix_cli_uses_target_dir_and_reaches_toolchain_tests(self):
        self.assertNotIn("CARGO_TARGET_DIR", self.env)
        target_dirs = (
            (None, self.repo / "target"),
            ("relative-target", self.repo / "relative-target"),
            (str(self.root / "absolute-target"), self.root / "absolute-target"),
        )
        for configured_target, target_root in target_dirs:
            with self.subTest(target_dir=configured_target):
                extra_env = ({} if configured_target is None
                             else {"CARGO_TARGET_DIR": configured_target})
                result = self.run_gate("portable-test", extra_env=extra_env)
                self.assert_ok(result)
                expected_cli = target_root / "debug" / "aros"
                self.assertTrue(expected_cli.is_file())
                self.assertTrue(os.access(expected_cli, os.X_OK))
                records = [json.loads(line) for line in
                           (self.root / "sources.jsonl").read_text().splitlines()]
                toolchain_tests = [
                    record for record in records
                    if record["tool"] == "cargo"
                    and record["args"] == self.SERIAL_UNIT_CALLS[1]
                ]
                self.assertEqual(len(toolchain_tests), 1)
                self.assertEqual(toolchain_tests[0]["sdk_cli"], str(expected_cli.resolve()))

    def test_failed_sdk_cli_build_does_not_create_binary_or_run_tests(self):
        (self.root / "fail-rust-build").touch()
        result = self.run_gate("portable-test")
        self.assertEqual(result.returncode, 23, result.stdout + result.stderr)
        self.assertEqual(
            self.calls("cargo"),
            [
                ["test", "--workspace", "--all-features", "--locked",
                 "--exclude", "aros-transpiler", "--exclude", "aros-verify",
                 "--exclude", "aros-common", "--exclude", "aros-toolchain",
                 "--exclude", "aros-cli"],
                self.SDK_CLI_BUILD_CALL,
            ],
        )
        self.assertFalse((self.repo / "target/debug/aros").exists())

    def test_explicit_integration_discovers_all_fixtures_including_grub(self):
        result = self.run_gate("test", source=True)
        self.assert_ok(result)
        self.assertEqual(len(self.calls("cmake")), 3)
        self.assertIn("GrubBuildTest.cmake", json.dumps(self.calls("cmake")))
        self.assertIn("3 executed, 0 host-qualified omission(s), 0 without external inputs, 3 discovered", result.stdout)
        self.assertIn("package-qualified engine fixtures discovered: 1", result.stdout)
        self.assertNotIn("LiteralGnuCompilerRoleTest.cmake", json.dumps(self.calls("cmake")))
        self.assertFalse(self.calls("npm"))

    def test_explicit_gnu_package_mode_routes_only_to_its_bounded_helper(self):
        inputs = {
            "AROS_TEST_SOURCE_ROOT": str(self.source),
            "AROS_TEST_GNU_SOURCE_PRESET": "fixture-rv32",
            "AROS_TEST_GNU_TOOLCHAIN_ROOT": str(self.root / "extracted-package"),
            "AROS_TEST_AROS": str(self.root / "target/debug/aros"),
        }
        result = self.run_gate("gnu-package-test", extra_env=inputs)
        self.assert_ok(result)
        self.assertEqual(
            self.calls("check-gnu-package-fixture"),
            [[inputs["AROS_TEST_SOURCE_ROOT"], inputs["AROS_TEST_GNU_SOURCE_PRESET"],
              inputs["AROS_TEST_GNU_TOOLCHAIN_ROOT"], inputs["AROS_TEST_AROS"]]],
        )
        self.assertFalse(self.calls("cargo"))
        self.assertFalse(self.calls("cmake"))
        self.assertFalse(self.calls("npm"))

    def test_every_stage_uses_the_contract_source(self):
        self.assert_ok(self.run_gate("test", source=True))
        records = [json.loads(line) for line in (self.root / "sources.jsonl").read_text().splitlines()]
        self.assertTrue(records)
        for record in records:
            self.assertEqual(Path(record["current"]).resolve(), self.source.resolve(), record)
            self.assertEqual(Path(record["mesa26"]).resolve(), self.source.resolve(), record)
        self.assertNotIn("cb6974f1c3de43c6f1168d69039af7c32e56153c",
                         (ROOT / "scripts/check-workspace.sh").read_text())

    def test_integration_identity_does_not_retarget_the_producer_source(self):
        self.write("contracts/aros-source-v1.toml",
                   f'[source]\ncommit = "{"1" * 40}"\n'
                   f'[integration]\ncommit = "{self.commit}"\n')
        self.assert_ok(self.run_gate("source-test", source=True))
        self.write("contracts/aros-source-v1.toml",
                   f'[source]\ncommit = "{"1" * 40}"\n'
                   f'[integration]\ncommit = "{"0" * 40}"\n')
        result = self.run_gate("source-test", source=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.calls("cargo"))

    def test_explicit_all_keeps_quality_docs_and_complete_integration(self):
        self.assert_ok(self.run_gate("all", source=True))
        self.assertIn(["fmt", "--all", "--", "--check"], self.calls("cargo"))
        self.assertIn(["run", "build"], self.calls("npm"))
        self.assertEqual(len(self.calls("cmake")), 3)
        self.assertEqual(self.calls("check-docs-audit"), [["../scripts/check-docs-audit.py"]])
        production_gate = (ROOT / "scripts/check-workspace.sh").read_text()
        docs_gate = production_gate.split("run_docs() {", 1)[1].split(
            "run_source_tests() {", 1
        )[0]
        self.assertIn("python3 ../scripts/check-docs-audit.py", docs_gate)
        self.assertNotIn("npm audit --audit-level=high", docs_gate)

    def test_failed_docs_audit_stops_before_build_or_deployment(self):
        (self.root / "fail-docs-audit").touch()
        result = self.run_gate("docs")
        self.assertEqual(result.returncode, 31, result.stdout + result.stderr)
        self.assertEqual(self.calls("npm"), [["ci", "--ignore-scripts"]])
        self.assertEqual(self.calls("check-docs-audit"), [["../scripts/check-docs-audit.py"]])
        self.assertFalse(self.calls("cmake"))

    def test_linux_reports_grub_omission_instead_of_full_host_coverage(self):
        (self.root / "linux").touch()
        result = self.run_gate("test", source=True)
        self.assert_ok(result)
        self.assertEqual(len(self.calls("cmake")), 2)
        self.assertNotIn("GrubBuildTest.cmake", json.dumps(self.calls("cmake")))
        self.assertIn("2 executed, 1 host-qualified omission(s), 0 without external inputs, 3 discovered", result.stdout)

    def test_a_fixture_without_its_external_inputs_is_named_and_not_counted(self):
        (self.fixtures / "NewTest.cmake").write_text(
            "# External inputs: AROS_TEST_FIXTURE_ONE AROS_TEST_FIXTURE_TWO\n")
        result = self.run_gate("test", source=True)
        self.assert_ok(result)
        self.assertNotIn("NewTest.cmake", json.dumps(self.calls("cmake")))
        self.assertIn("engine test not run: NewTest.cmake needs "
                      "AROS_TEST_FIXTURE_ONE AROS_TEST_FIXTURE_TWO", result.stdout)
        self.assertIn("2 executed, 0 host-qualified omission(s), 1 without external inputs, "
                      "3 discovered", result.stdout)
        # One selected input is a request to run it; the fixture checks the rest.
        result = self.run_gate("test", source=True,
                               extra_env={"AROS_TEST_FIXTURE_TWO": "selected"})
        self.assert_ok(result)
        self.assertIn("NewTest.cmake", json.dumps(self.calls("cmake")))

    def test_empty_engine_inventory_cannot_pass_integration(self):
        for fixture in self.fixtures.iterdir():
            if fixture.is_file():
                fixture.unlink()
        result = self.run_gate("test", source=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no CMake engine contract tests", result.stderr)

    def test_source_mismatch_dirty_and_missing_source_fail_before_test_tools(self):
        self.assertNotEqual(self.run_gate("source-test").returncode, 0)
        self.assertFalse(self.calls("cargo"))
        self.write("contracts/aros-source-v1.toml", '[source]\ncommit = "' + "0" * 40 + '"\n')
        self.assertNotEqual(self.run_gate("test", source=True).returncode, 0)
        self.assertFalse(self.calls("cargo"))
        self.write("contracts/aros-source-v1.toml", f'[source]\ncommit = "{self.commit}"\n')
        (self.source / "untracked").write_text("not qualified\n")
        self.assertNotEqual(self.run_gate("source-test", source=True).returncode, 0)
        self.assertFalse(self.calls("cargo"))

    def test_conflicting_source_and_invalid_modes_fail_before_any_tools(self):
        for mode in ((), ("check",), ("portable-test",), ("unknown",), ("test", "extra")):
            result = self.run_gate(*mode, source=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(self.calls("cargo"))
            self.assertFalse(self.calls("cmake"))

    def test_rust_and_engine_failures_are_not_success_or_omissions(self):
        (self.root / "fail-rust").touch()
        self.assertEqual(self.run_gate("test", source=True).returncode, 23)
        self.assertFalse(self.calls("cmake"))
        (self.root / "fail-rust").unlink()
        (self.root / "fail-engine").touch()
        result = self.run_gate("test", source=True)
        self.assertNotEqual(result.returncode, 0)
        # Every fixture runs, so one report names all failures.
        for name in ("AhiBuildTest.cmake", "GrubBuildTest.cmake", "NewTest.cmake"):
            self.assertIn("engine test FAILED: " + name, result.stderr)
        self.assertNotIn("engine tests passed", result.stdout)

    def test_ci_uses_a_fail_closed_host_planner_and_runs_portable_tests_on_every_lane(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        planner = (ROOT / "scripts/plan_ci_platform_matrix.py").read_text()
        self.assertIn("name: Tests (${{ matrix.name }})", workflow)
        self.assertIn("name: Plan host matrix", workflow)
        self.assertIn("needs: platform-plan", workflow)
        self.assertIn("matrix: ${{ fromJSON(needs.platform-plan.outputs.matrix) }}", workflow)
        self.assertIn("scripts/plan_ci_platform_matrix.py", workflow)
        self.assertIn("- cron: '41 3 * * 1'", workflow)
        self.assertIn("options: [fast, full]", workflow)
        self.assertIn("run: scripts/check-workspace.sh portable-test", workflow)
        for name in ("linux-x86_64", "linux-aarch64", "macos-aarch64"):
            self.assertIn('"name": "' + name + '"', planner)
        self.assertNotIn("macos-15-intel", planner)
        self.assertIn('".release-please-manifest.json" in changed_paths', planner)
        self.assertIn("BEFORE_SHA: ${{ github.event.before }}", workflow)
        self.assertIn('git diff --name-only --no-renames "$BEFORE_SHA" "$PUSH_SHA"', workflow)
        self.assertIn("documentation-only pull request", planner)
        self.assertIn("pull request changes executable or unclassified inputs", planner)
        portable = workflow.split("      - name: Run portable workspace tests\n", 1)[1]
        portable = portable.split("\n\n", 1)[0]
        self.assertNotIn("if:", portable)
        # One Linux job runs the source-coupled Rust and engine tests against
        # the pinned AROS checkout whenever the planner asks for it.
        source = workflow.split("\n  source-test:\n", 1)[1]
        self.assertIn("if: fromJSON(needs.platform-plan.outputs.matrix)"
                      ".include[0].source_qualification", source)
        self.assertIn("ref: ${{ steps.contract.outputs.integration_commit }}", source)
        self.assertIn("submodules: recursive", source)
        self.assertIn("run: scripts/check-workspace.sh test\n", source)
        for retired in ("AROS_TEST_MESA20_SOURCE_ROOT", "metaneutrons/AROS-NX"):
            self.assertNotIn(retired, workflow)
        self.assertNotIn("continue-on-error", workflow)

    def test_release_qualification_is_explicit_or_tag_addressed(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        trigger = workflow.split("permissions:", 1)[0]
        self.assertNotIn("pull_request:", trigger)
        self.assertIn("workflow_dispatch:", trigger)
        self.assertNotIn("push:", trigger)
        self.assertNotIn("tags:", trigger)

    def test_release_start_waits_for_green_main_workflows(self):
        workflow = (ROOT / ".github/workflows/release-please.yml").read_text()
        trigger = workflow.split("permissions:", 1)[0]
        self.assertIn("workflow_run:\n    workflows: [Workspace CI, CodeQL]\n", trigger)
        self.assertIn("types: [completed]\n    branches: [main]", trigger)
        self.assertIn(
            "if: github.ref == 'refs/heads/main' && github.event_name != 'workflow_run'",
            workflow,
        )
        self.assertIn(
            "if: github.ref == 'refs/heads/main' && github.event_name != 'push'",
            workflow,
        )
        admission = workflow.split("  release-admission:\n", 1)[1].split(
            "\n  release-start:\n", 1
        )[0]
        start = workflow.split("  release-start:\n", 1)[1]
        self.assertIn(
            "environment: release\n    permissions:\n      contents: read\n      pull-requests: read\n      actions: read",
            admission,
        )
        self.assertIn("ready: ${{ steps.admission.outputs.ready }}", admission)
        self.assertIn("candidate: ${{ steps.admission.outputs.candidate }}", admission)
        self.assertIn("GH_TOKEN: ${{ github.token }}", admission)
        self.assertNotIn("secrets.", admission)
        self.assertNotIn("GOVERNANCE_TOKEN", admission)
        self.assertIn("GH_TOKEN: ${{ github.token }}", admission)
        self.assertIn("ref: main\n          persist-credentials: false", admission)
        self.assertIn("trap cleanup EXIT", admission)
        self.assertIn("trap 'exit 130' HUP INT TERM", admission)
        self.assertIn("python3 scripts/release/release-automation.py admit", admission)
        self.assertIn(
            "--output \"$RUNNER_TEMP/release-admission.json\" --github-output \"$GITHUB_OUTPUT\"",
            admission,
        )
        self.assertIn("needs: release-admission", start)
        self.assertIn("needs.release-admission.outputs.ready == 'true'", start)
        self.assertIn("environment: release-please", start)
        self.assertIn("contents: write\n      pull-requests: write\n      actions: write", start)
        self.assertIn("ADMISSION_JSON: ${{ needs.release-admission.outputs.candidate }}", start)
        self.assertIn("python3 scripts/release/release-automation.py recheck", start)
        self.assertIn("python3 scripts/release/release-automation.py start", start)
        self.assertNotIn("python3 scripts/release/release-automation.py admit", start)
        self.assertNotIn("secrets.", start)
        self.assertIn("RP_TAG: ${{ steps.candidate.outputs.tag_name }}", start)
        self.assertIn("RP_SHA: ${{ steps.candidate.outputs.sha }}", start)
        self.assertIn("RP_ID: ${{ steps.candidate.outputs.id }}", start)

    def test_release_boolean_fields_accept_the_valid_false_value(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertNotIn('select(type == "boolean")', workflow)
        self.assertGreaterEqual(
            workflow.count('if type == "boolean" then . else error('), 6
        )
        extractor = (
            'jq -r --arg field "$field" '
            '\'.[$field] | if type == "boolean" then . '
            'else error("release field must be Boolean") end\''
        )
        script = "\n".join((
            "set -euo pipefail",
            "state='{\"draft\":true,\"prerelease\":false,\"immutable\":false}'",
            "for field in draft prerelease immutable; do",
            f"  value=$({extractor} <<<\"$state\")",
            "  [[ $value == true || $value == false ]]",
            "done",
            "state='{\"draft\":true,\"prerelease\":\"false\",\"immutable\":false}'",
            "field=prerelease",
            f"if {extractor} <<<\"$state\" >/dev/null; then exit 1; fi",
        ))
        result = subprocess.run(
            ["bash", "-c", script], capture_output=True, text=True, timeout=30
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_channel_recovery_reconstructs_only_an_immutable_release(self):
        release = (ROOT / ".github/workflows/release.yml").read_text()
        ecosystem = (ROOT / ".github/workflows/publish-ecosystem.yml").read_text()
        caller = release.split("  ecosystem:\n", 1)[1].split("\n  final-audit:", 1)[0]
        self.assertIn("secrets: inherit", caller)
        self.assertIn("workflow_dispatch:", ecosystem)
        self.assertIn("Reconstruct and verify immutable release staging", ecosystem)
        self.assertIn("manual channel recovery must run from protected main", ecosystem)
        self.assertIn("recovery requires an annotated tag", ecosystem)
        self.assertIn("supplied release identity differs from the immutable tag", ecosystem)
        self.assertIn("recovery requires an immutable stable GitHub release", ecosystem)
        self.assertIn("--mode exact", ecosystem)
        self.assertIn("gh attestation verify", ecosystem)
        self.assertIn("name: qualified-release-staging", ecosystem)
        self.assertIn("needs: recovery", ecosystem)

    def test_channel_guard_admits_only_the_release_and_main_recovery_callers(self):
        workflow = (ROOT / ".github/workflows/publish-ecosystem.yml").read_text()
        recovery_step = workflow.split(
            "      - name: Reconstruct only the exact immutable final release\n", 1
        )[1].split("      - if:", 1)[0]
        self.assertIn(
            "CALLER_WORKFLOW_REF: ${{ github.workflow_ref }}", recovery_step
        )
        run_body = recovery_step.split("        run: |\n", 1)[1]
        guard = textwrap.dedent(run_body.split('          [[ "$TAG" =~', 1)[0])
        self.assertIn('"$CALLER_WORKFLOW_REF"', guard)
        repository_guard = '[[ "$GITHUB_REPOSITORY" == metaneutrons/aros-tools ]]'
        self.assertIn(repository_guard, guard)
        self.assertLess(run_body.index(repository_guard),
                        run_body.index('if [[ "$CALLER_WORKFLOW_REF"'))
        guard_start = run_body.index('if [[ "$CALLER_WORKFLOW_REF"')
        self.assertLess(guard_start, run_body.index("git fetch"))
        self.assertLess(guard_start, run_body.index('release=$(gh api'))

        repository = "metaneutrons/aros-tools"
        tag = "v0.6.0"
        release_caller = (
            f"{repository}/.github/workflows/release.yml@refs/tags/{tag}"
        )
        recovery_caller = (
            f"{repository}/.github/workflows/publish-ecosystem.yml@refs/heads/main"
        )
        release_context = {
            "CALLER_WORKFLOW_REF": release_caller,
            "GITHUB_EVENT_NAME": "workflow_dispatch",
            "GITHUB_REF": f"refs/tags/{tag}",
            "GITHUB_REPOSITORY": repository,
            "TAG": tag,
        }
        cases = (
            ("tagged release caller", {}, True, None),
            ("main recovery caller", {
                "CALLER_WORKFLOW_REF": recovery_caller,
                "GITHUB_REF": "refs/heads/main",
            }, True, None),
            (
                "wrong workflow",
                {"CALLER_WORKFLOW_REF":
                    f"{repository}/.github/workflows/other.yml@refs/tags/{tag}"},
                False,
                "channel publication caller is not admitted",
            ),
            (
                "cross-repository caller",
                {"CALLER_WORKFLOW_REF":
                    f"attacker/aros-tools/.github/workflows/release.yml@refs/tags/{tag}"},
                False,
                "channel publication caller is not admitted",
            ),
            (
                "external repository and matching caller",
                {
                    "GITHUB_REPOSITORY": "attacker/aros-tools",
                    "CALLER_WORKFLOW_REF": (
                        f"attacker/aros-tools/.github/workflows/release.yml@refs/tags/{tag}"
                    ),
                },
                False,
                "channel publication repository is not admitted",
            ),
            (
                "release workflow on a branch",
                {"CALLER_WORKFLOW_REF":
                    f"{repository}/.github/workflows/release.yml@refs/heads/main",
                 "GITHUB_REF": "refs/heads/main"},
                False,
                "channel publication caller is not admitted",
            ),
            (
                "caller tag differs from input tag",
                {
                    "CALLER_WORKFLOW_REF":
                        f"{repository}/.github/workflows/release.yml@refs/tags/v0.5.0",
                    "GITHUB_REF": "refs/tags/v0.5.0",
                },
                False,
                "channel publication caller is not admitted",
            ),
            (
                "release ref differs from caller tag",
                {"GITHUB_REF": "refs/heads/main"},
                False,
                "automatic channel publication must match the release tag",
            ),
            (
                "recovery caller with tag ref",
                {
                    "CALLER_WORKFLOW_REF": recovery_caller,
                    "GITHUB_REF": f"refs/tags/{tag}",
                },
                False,
                "manual channel recovery must run from protected main",
            ),
            (
                "recovery caller with wrong event",
                {
                    "CALLER_WORKFLOW_REF": recovery_caller,
                    "GITHUB_REF": "refs/heads/main",
                    "GITHUB_EVENT_NAME": "push",
                },
                False,
                "manual channel recovery must run from protected main",
            ),
            (
                "wrong event",
                {"GITHUB_EVENT_NAME": "push"},
                False,
                "automatic channel publication must match the release tag",
            ),
            (
                "missing caller ref",
                {"CALLER_WORKFLOW_REF": ""},
                False,
                "channel publication caller is not admitted",
            ),
        )
        followup = self.root / "channel-followup.sh"
        script = guard + '\n: > "$CHANNEL_GUARD_FOLLOWUP"\n'
        for name, overrides, admitted, reason in cases:
            with self.subTest(case=name):
                followup.unlink(missing_ok=True)
                result = subprocess.run(
                    ["bash", "-c", script],
                    env={**self.env, **release_context, **overrides,
                         "CHANNEL_GUARD_FOLLOWUP": str(followup)},
                    capture_output=True, text=True, timeout=30,
                )
                if admitted:
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    self.assertTrue(followup.exists())
                else:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("::error::AP7200", result.stdout + result.stderr)
                    self.assertIn(reason, result.stdout + result.stderr)
                    self.assertFalse(followup.exists())

        # The former guard treated every workflow_dispatch tag ref as an
        # invalid manual recovery. Keep a counterprobe for the real release
        # caller shape that exposed that regression.
        old_guard = textwrap.dedent("""\
            set -euo pipefail
            if [[ "$GITHUB_EVENT_NAME" == workflow_dispatch && \
                  "$GITHUB_REF" != refs/heads/main ]]; then
              echo '::error::AP7200 manual channel recovery must run from protected main'
              exit 1
            fi
        """)
        old_result = subprocess.run(
            ["bash", "-c", old_guard],
            env={**self.env, **release_context},
            capture_output=True, text=True, timeout=30,
        )
        self.assertNotEqual(old_result.returncode, 0)
        self.assertIn(
            "manual channel recovery must run from protected main",
            old_result.stdout + old_result.stderr,
        )

    def test_public_apt_install_keeps_system_dependencies_without_host_state_mutation(self):
        ecosystem = (ROOT / ".github/workflows/publish-ecosystem.yml").read_text()
        install = ecosystem.split("  apt-install:\n", 1)[1].split("\n  homebrew:\n", 1)[0]
        self.assertIn('sourceparts="$apt_root/system-sources"', install)
        self.assertIn('/etc/apt/sources.list.d/ubuntu.sources', install)
        self.assertIn('AP7233 no Ubuntu dependency source is available on this runner', install)
        self.assertIn('Dir::Etc::sourcelist="$archive_source"', install)
        self.assertIn('Dir::Etc::sourceparts="$sourceparts"', install)
        self.assertIn('Dir::State::lists="$lists"', install)
        self.assertIn('Dir::Cache::archives="$archives"', install)
        self.assertIn('Signed-By: %s', install)
        self.assertNotIn('Dir::Etc::sourceparts=-', install)
        self.assertNotIn('/etc/apt/sources.list.d/aros-tools.sources', install)
        self.assertNotIn('/usr/share/keyrings/$keyring', install)

    def test_release_draft_resolution_waits_for_tag_consistency_without_a_second_create(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn("resolve_created_draft()", workflow)
        self.assertIn("for delay in 0 1 2 4 8 16 32 64 128", workflow)
        self.assertIn("if ((delay > 0)); then", workflow)
        self.assertIn(
            'if [[ $(jq \'length\' "$RUNNER_TEMP/release-matches.json") == 1 ]]; then',
            workflow,
        )
        self.assertNotIn(
            '[[ $(jq \'length\' "$RUNNER_TEMP/release-matches.json") == 1 ]] && return 0',
            workflow,
        )
        self.assertIn("newly created draft did not become tag-addressable", workflow)
        self.assertIn("create_exact_draft()", workflow)
        self.assertIn('"${create[@]}" > "$RUNNER_TEMP/draft-create.out" 2> "$create_error" || create_status=$?', workflow)
        self.assertIn('--slurp --compact-output --exit-status', workflow)
        self.assertIn("draft creation succeeded without an exact bound response", workflow)
        self.assertIn('draft create response is not one exact object', workflow)
        self.assertIn("draft creation did not yield a tag-addressable draft", workflow)
        self.assertNotIn("gh release create", workflow)
        create_block = workflow.split('create=(gh api --method POST', 1)[1].split(
            'elif [[ "$RECOVERED_KIND" == absent ]]', 1
        )[0]
        self.assertIn("create_exact_draft", create_block)

        function = "resolve_created_draft() {\n" + textwrap.dedent(
            workflow.split("          resolve_created_draft() {\n", 1)[1].split(
                "          download_by_id()", 1
            )[0]
        )
        with tempfile.TemporaryDirectory() as temporary:
            script = "\n".join((
                "set -euo pipefail",
                f"export RUNNER_TEMP={temporary!r}",
                "export TAG=v1.2.3 expected_prerelease=false",
                "calls=0",
                "resolve_by_tag() {",
                "  calls=$((calls + 1))",
                "  if (( calls == 1 )); then",
                "    printf '[]' > \"$RUNNER_TEMP/release-matches.json\"",
                "  else",
                "    printf '[{\\\"id\\\":1}]' > \"$RUNNER_TEMP/release-matches.json\"",
                "  fi",
                "}",
                "sleep() { :; }",
                function,
                "resolve_created_draft",
                "[[ $calls == 2 ]]",
            ))
            result = subprocess.run(
                ["bash", "-c", script], capture_output=True, text=True, timeout=30
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_release_draft_discovery_settles_before_classifying_the_tag_as_absent(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn("settle_private_draft_discovery()", workflow)
        self.assertIn("for delay in 0 3 6 12 24", workflow)
        self.assertIn("The loop is read-only and cannot create or alter a release", workflow)
        settlement = "settle_private_draft_discovery() {\n" + textwrap.dedent(
            workflow.split("          settle_private_draft_discovery() {\n", 1)[1].split(
                "          if ! settle_private_draft_discovery; then", 1
            )[0]
        )
        with tempfile.TemporaryDirectory() as temporary:
            script = "\n".join((
                "set -euo pipefail",
                f"handoff={temporary!r}",
                "calls=0",
                "resolve_release_list() {",
                "  calls=$((calls + 1))",
                "  if (( calls < 3 )); then",
                "    printf '[]' > \"$handoff/matches.json\"",
                "  else",
                "    printf '[{\\\"id\\\":1}]' > \"$handoff/matches.json\"",
                "  fi",
                "}",
                "sleep() { :; }",
                settlement,
                "settle_private_draft_discovery",
                "[[ $calls == 3 ]]",
            ))
            result = subprocess.run(
                ["bash", "-c", script], capture_output=True, text=True, timeout=30
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_release_draft_recovery_handles_nonzero_create_after_side_effect(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        resolver = "resolve_created_draft() {\n" + textwrap.dedent(
            workflow.split("          resolve_created_draft() {\n", 1)[1].split(
                "          create_exact_draft()", 1
            )[0]
        )
        creator = "create_exact_draft() {\n" + textwrap.dedent(
            workflow.split("          create_exact_draft() {\n", 1)[1].split(
                "          download_by_id()", 1
            )[0]
        )
        with tempfile.TemporaryDirectory() as temporary:
            script = "\n".join((
                "set -euo pipefail",
                f"export RUNNER_TEMP={temporary!r}",
                "export TAG=v1.2.3 expected_prerelease=false",
                "calls=0",
                "resolve_by_tag() {",
                "  calls=$((calls + 1))",
                "  if (( calls == 1 )); then",
                "    printf '[]' > \"$RUNNER_TEMP/release-matches.json\"",
                "  else",
                "    printf '[{\\\"id\\\":1}]' > \"$RUNNER_TEMP/release-matches.json\"",
                "  fi",
                "}",
                "sleep() { :; }",
                "create_after_side_effect() { printf created; return 1; }",
                "create=(create_after_side_effect)",
                "mkdir candidate",
                "printf notes > candidate/RELEASE_NOTES.md",
                resolver,
                creator,
                "create_exact_draft",
                "[[ $calls == 2 ]]",
            ))
            result = subprocess.run(
                ["bash", "-c", script], capture_output=True, text=True,
                timeout=30, cwd=temporary,
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_release_draft_recovery_refuses_nonzero_create_without_exact_draft(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        resolver = "resolve_created_draft() {\n" + textwrap.dedent(
            workflow.split("          resolve_created_draft() {\n", 1)[1].split(
                "          create_exact_draft()", 1
            )[0]
        )
        creator = "create_exact_draft() {\n" + textwrap.dedent(
            workflow.split("          create_exact_draft() {\n", 1)[1].split(
                "          download_by_id()", 1
            )[0]
        )
        with tempfile.TemporaryDirectory() as temporary:
            script = "\n".join((
                "set -euo pipefail",
                f"export RUNNER_TEMP={temporary!r}",
                "export TAG=v1.2.3 expected_prerelease=false",
                "calls=0",
                "resolve_by_tag() {",
                "  calls=$((calls + 1))",
                "  printf '[]' > \"$RUNNER_TEMP/release-matches.json\"",
                "}",
                "sleep() { :; }",
                "create_without_side_effect() { return 1; }",
                "create=(create_without_side_effect)",
                "mkdir candidate",
                "printf notes > candidate/RELEASE_NOTES.md",
                resolver,
                creator,
                "if create_exact_draft; then exit 1; fi",
                "[[ $calls == 9 ]]",
            ))
            result = subprocess.run(
                ["bash", "-c", script], capture_output=True, text=True,
                timeout=30, cwd=temporary,
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("draft creation did not yield a tag-addressable draft", result.stdout)

    def test_release_draft_recovery_accepts_the_exact_create_response_without_lookup(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        creator = "create_exact_draft() {\n" + textwrap.dedent(
            workflow.split("          create_exact_draft() {\n", 1)[1].split(
                "          download_by_id()", 1
            )[0]
        )
        with tempfile.TemporaryDirectory() as temporary:
            script = "\n".join((
                "set -euo pipefail",
                f"export RUNNER_TEMP={temporary!r}",
                "export TAG=v1.2.3 expected_prerelease=false",
                "mkdir candidate",
                "printf notes > candidate/RELEASE_NOTES.md",
                "resolve_created_draft() { exit 91; }",
                "create_exact_response() {",
                "  printf '%s' '{\"id\":1,\"tag_name\":\"v1.2.3\",\"name\":\"aros-tools v1.2.3\",\"body\":\"notes\",\"draft\":true,\"prerelease\":false,\"immutable\":false}'",
                "  printf 'transport diagnostic' >&2",
                "}",
                "create=(create_exact_response)",
                creator,
                "create_exact_draft",
                "jq -e 'length == 1 and .[0].id == 1' \"$RUNNER_TEMP/release-matches.json\" >/dev/null",
                "[[ $(cat \"$RUNNER_TEMP/draft-create.err\") == 'transport diagnostic' ]]",
            ))
            result = subprocess.run(
                ["bash", "-c", script], capture_output=True, text=True,
                timeout=30, cwd=temporary,
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
