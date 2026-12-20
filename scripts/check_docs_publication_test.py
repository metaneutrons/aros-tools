"""Regression tests for the documentation publication boundary."""

from __future__ import annotations

import importlib.util
import json
import pathlib
import tempfile
import unittest


MODULE_PATH = pathlib.Path(__file__).with_name("check-docs-publication.py")
SPEC = importlib.util.spec_from_file_location("check_docs_publication", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
CHECKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECKER)


def valid_configuration() -> dict[str, object]:
    return dict(CHECKER.EXPECTED_CONFIGURATION)


def write_assets(root: pathlib.Path) -> pathlib.Path:
    publication = root / "worker-dist"
    assets = publication / "aros-tools"
    assets.mkdir(parents=True)
    (assets / "index.html").write_text("index", encoding="utf-8")
    (assets / "404.html").write_text("missing", encoding="utf-8")
    (publication / "404.html").write_text("missing", encoding="utf-8")
    return publication


class DocumentationPublicationTests(unittest.TestCase):
    def test_accepts_exact_static_boundary(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = pathlib.Path(temporary)
            configuration = root / "vercel.json"
            configuration.write_text(json.dumps(valid_configuration()), encoding="utf-8")
            publication = write_assets(root)

            CHECKER.validate_configuration(configuration)
            CHECKER.validate_assets(publication)

    def test_rejects_rewrite(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            configuration = pathlib.Path(temporary) / "vercel.json"
            payload = valid_configuration()
            payload["rewrites"] = [{"source": "/(.*)", "destination": "https://example.com/$1"}]
            configuration.write_text(json.dumps(payload), encoding="utf-8")

            with self.assertRaisesRegex(SystemExit, "static-only contract"):
                CHECKER.validate_configuration(configuration)

    def test_rejects_build_command(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            configuration = pathlib.Path(temporary) / "vercel.json"
            payload = valid_configuration()
            payload["buildCommand"] = "npm run build"
            configuration.write_text(json.dumps(payload), encoding="utf-8")

            with self.assertRaisesRegex(SystemExit, "static-only contract"):
                CHECKER.validate_configuration(configuration)

    def test_rejects_symlink_in_asset_tree(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = pathlib.Path(temporary)
            publication = write_assets(root)
            (publication / "aros-tools/escape").symlink_to(root)

            with self.assertRaisesRegex(SystemExit, "symbolic link"):
                CHECKER.validate_assets(publication)

    def test_rejects_extra_root_entry(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = pathlib.Path(temporary)
            publication = write_assets(root)
            (publication / "index.html").write_text("other", encoding="utf-8")

            with self.assertRaisesRegex(SystemExit, "only 404.html"):
                CHECKER.validate_assets(publication)

    def test_rejects_divergent_root_404(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = pathlib.Path(temporary)
            publication = write_assets(root)
            (publication / "404.html").write_text("other", encoding="utf-8")

            with self.assertRaisesRegex(SystemExit, "differs"):
                CHECKER.validate_assets(publication)


if __name__ == "__main__":
    unittest.main()
