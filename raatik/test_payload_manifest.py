#!/usr/bin/env python3
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from generate_payload_manifest import MANIFEST_NAME, write_manifest


class PayloadManifestTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.release = Path(self.tempdir.name)

    def tearDown(self) -> None:
        self.tempdir.cleanup()

    def _write(self, relative: str, content: bytes = b"abc") -> None:
        path = self.release / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)

    def _manifest(self) -> dict:
        return json.loads((self.release / MANIFEST_NAME).read_text(encoding="utf-8"))

    def test_lists_every_file_with_size_and_hash_in_ordinal_order(self) -> None:
        self._write("raatikdesk.exe")
        self._write("data/flutter_assets/a.json", b"")
        self._write("Zeta.dll", b"z")

        write_manifest(self.release, "2027.0.1")

        manifest = self._manifest()
        self.assertEqual(manifest["schema"], 1)
        self.assertEqual(manifest["version"], "2027.0.1")
        self.assertEqual(
            [f["path"] for f in manifest["files"]],
            ["Zeta.dll", "data/flutter_assets/a.json", "raatikdesk.exe"],
        )
        self.assertEqual(
            manifest["files"][2],
            {"path": "raatikdesk.exe", "sizeBytes": 3, "sha256": hashlib.sha256(b"abc").hexdigest()},
        )

    def test_the_manifest_does_not_list_itself_on_a_rerun(self) -> None:
        self._write("raatikdesk.exe")

        write_manifest(self.release, "2027.0.1")
        write_manifest(self.release, "2027.0.1")

        self.assertEqual([f["path"] for f in self._manifest()["files"]], ["raatikdesk.exe"])

    def test_config_history_and_secrets_are_refused(self) -> None:
        for name in ("RaatikDesk.toml", "data/.env", "history.db", "key.pem", "raatikdesk.log"):
            with self.subTest(name=name):
                self._write(name)
                with self.assertRaises(ValueError):
                    write_manifest(self.release, "2027.0.1")
                (self.release / name).unlink()

    def test_an_empty_directory_or_a_bad_version_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            write_manifest(self.release, "2027.0.1")
        self._write("raatikdesk.exe")
        with self.assertRaises(ValueError):
            write_manifest(self.release, "2027.0.01")


if __name__ == "__main__":
    unittest.main()
