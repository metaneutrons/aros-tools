"""Keep development integration identity separate from immutable producer pins."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class SourceContractTests(unittest.TestCase):
    def validate(self, integration="", workflow_commit="a" * 40, repository="owner/source", *, outputs=False):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            contract = root / "source.toml"
            contract.write_text(
                f'schema_version = 1\n[source]\nrepository = "{repository}"\n'
                f'commit = "{"a" * 40}"\n[producer]\nrepository = "owner/producer"\n'
                f'commit = "{"b" * 40}"\nworkflow = ".github/workflows/build.yml"\n'
                + integration
            )
            workflow = root / "build.yml"
            workflow.write_text(f'env:\n  AROS_SOURCE_REPOSITORY: {repository}\n'
                                f'  AROS_SOURCE_COMMIT: {workflow_commit}\n')
            return subprocess.run(
                [sys.executable, str(ROOT / "scripts/validate-source-contract.py"),
                 "--contract", str(contract), "--producer-workflow", str(workflow)]
                + (["--print-outputs"] if outputs else []),
                capture_output=True, text=True, timeout=30,
            )

    def test_original_contract_remains_valid(self):
        result = self.validate()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_independent_integration_identity_preserves_producer_check(self):
        integration = ('[integration]\nrepository = "owner/source"\n'
                       f'commit = "{"c" * 40}"\n')
        result = self.validate(integration)
        self.assertEqual(result.returncode, 0, result.stderr)
        result = self.validate(integration, workflow_commit="c" * 40)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("producer commit mismatch", result.stderr)

    def test_development_fork_preserves_release_repository(self):
        integration = '[integration]\nrepository = "metaneutrons/AROS"\ncommit = "' + "c" * 40 + '"\n'
        result = self.validate(integration, repository="aros-development-team/AROS")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual(self.validate(integration).returncode, 0)

    def test_ci_exports_only_verified_inputs(self):
        fork = '[integration]\nrepository = "metaneutrons/AROS"\ncommit = "' + "c" * 40 + '"\n'
        result = self.validate(fork, repository="aros-development-team/AROS", outputs=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), [
            "producer_repository=owner/producer",
            "producer_commit=" + "b" * 40,
            "producer_workflow=.github/workflows/build.yml",
            "integration_repository=metaneutrons/AROS",
            "integration_commit=" + "c" * 40,
        ])
        for rejected in (self.validate(fork, outputs=True),
                         self.validate(workflow_commit="d" * 40, outputs=True)):
            self.assertNotEqual(rejected.returncode, 0)
            self.assertEqual(rejected.stdout, "")

    def test_wrong_integration_repository_is_rejected(self):
        result = self.validate('[integration]\nrepository = "other/source"\n'
                               f'commit = "{"c" * 40}"\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("repositories must agree", result.stderr)

    def test_malformed_integration_identity_is_rejected(self):
        result = self.validate('[integration]\nrepository = "owner/source"\ncommit = "main"\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("integration.commit", result.stderr)

    def test_unknown_integration_field_is_rejected(self):
        result = self.validate('[integration]\nrepository = "owner/source"\n'
                               f'commit = "{"c" * 40}"\nunchecked = true\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("keys differ", result.stderr)


if __name__ == "__main__":
    unittest.main()
