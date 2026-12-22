#!/usr/bin/env python3
import hashlib
import json
import shutil
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import verify_release_version as gate

VERSION = "2027.0.1"

SOURCES = {
    "Cargo.toml": '[package]\nname = "rustdesk"\nversion = "2027.0.1"\n\n[dependencies]\nfoo = { version = "1.0" }\n',
    "libs/portable/Cargo.toml": '[package]\nname = "rustdesk-portable-packer"\nversion = "2027.0.1"\n',
    "Cargo.lock": '[[package]]\nname = "rustdesk"\nversion = "2027.0.1"\n\n'
                  '[[package]]\nname = "rustdesk-portable-packer"\nversion = "2027.0.1"\n',
    "flutter/pubspec.yaml": "name: flutter_hbb\nversion: 2027.0.1+20270001\n",
    ".github/workflows/raatik-windows.yml": 'env:\n  VERSION: "2027.0.1"\n',
    "src/version.rs": 'pub const VERSION: &str = "2027.0.1";\n',
}


def pe_bytes(machine: int = 0x8664) -> bytes:
    data = bytearray(0x100)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3C, 0x40)
    data[0x40:0x44] = b"PE\0\0"
    struct.pack_into("<H", data, 0x44, machine)
    return bytes(data)


def resource(**changes) -> dict:
    values = {
        "ProductName": "RaatikDesk",
        "ProductVersion": VERSION,
        "FileMajorPart": 2027,
        "FileMinorPart": 0,
        "FileBuildPart": 1,
    }
    values.update(changes)
    return values


class GateTestCase(unittest.TestCase):
    def setUp(self) -> None:
        self.tempdir = tempfile.TemporaryDirectory()
        self.root = Path(self.tempdir.name) / "tree"
        for relative, text in SOURCES.items():
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        self.exe = Path(self.tempdir.name) / f"RaatikDesk-{VERSION}-install.exe"
        self.runner = Path(self.tempdir.name) / "raatikdesk.exe"
        self.exe.write_bytes(pe_bytes())
        self.runner.write_bytes(pe_bytes())
        self.resources = {
            self.exe.name: resource(),
            self.runner.name: resource(ProductVersion=f"{VERSION}+20270001"),
        }
        self.runtime = VERSION

    def tearDown(self) -> None:
        self.tempdir.cleanup()

    def check(self) -> list:
        return gate.check_release(
            self.root, VERSION, self.exe, self.runner,
            read_resource=lambda path: self.resources[path.name],
            run_version=lambda path: self.runtime,
        )


class SourceTests(GateTestCase):
    def test_matching_sources_pass_and_every_place_is_reported(self) -> None:
        found = gate.source_versions(self.root)

        self.assertEqual(gate.check_sources(self.root, VERSION), [])
        self.assertEqual({v for _, v in found}, {VERSION})
        self.assertEqual(len(found), 7)

    def test_each_source_that_differs_fails(self) -> None:
        for relative, text in SOURCES.items():
            with self.subTest(source=relative):
                path = self.root / relative
                path.write_text(text.replace(VERSION, "2027.0.2"), encoding="utf-8")
                errors = gate.check_sources(self.root, VERSION)
                self.assertTrue(errors and all(relative in e for e in errors), errors)
                path.write_text(text, encoding="utf-8")

    def test_missing_source_fails_but_the_generated_file_is_optional_before_a_build(self) -> None:
        (self.root / "src/version.rs").unlink()
        self.assertEqual(gate.check_sources(self.root, VERSION), [])
        self.assertTrue(gate.check_sources(self.root, VERSION, built=True))

        (self.root / "flutter/pubspec.yaml").unlink()
        self.assertTrue(gate.check_sources(self.root, VERSION))

    def test_pubspec_without_a_build_number_fails(self) -> None:
        (self.root / "flutter/pubspec.yaml").write_text(f"version: {VERSION}\n", encoding="utf-8")
        self.assertTrue(gate.check_sources(self.root, VERSION))

    def test_version_argument_must_be_canonical(self) -> None:
        for version in ("2027.0.01", "2027.0", "2027.0.1.0", "v2027.0.1"):
            with self.subTest(version=version):
                self.assertTrue(gate.check_sources(self.root, version))


class BinaryTests(GateTestCase):
    def test_matching_normalized_versions_pass(self) -> None:
        self.resources[self.exe.name] = resource(ProductVersion=f"{VERSION}.0")
        self.assertEqual(self.check(), [])

    def test_each_resource_that_differs_fails(self) -> None:
        changes = (
            {"ProductName": "RustDesk"},
            {"ProductVersion": "2027.0.2"},
            {"ProductVersion": "2027.0"},
            {"FileMajorPart": 2026},
            {"FileMinorPart": 1},
            {"FileBuildPart": 2},
        )
        for name in (self.exe.name, self.runner.name):
            original = self.resources[name]
            for change in changes:
                with self.subTest(binary=name, change=change):
                    self.resources[name] = resource(**change)
                    errors = self.check()
                    self.assertTrue(errors and all(name in e for e in errors), errors)
            self.resources[name] = original

    def test_x86_binary_fails(self) -> None:
        self.runner.write_bytes(pe_bytes(0x14C))
        self.assertTrue(self.check())

    def test_runtime_version_that_differs_fails(self) -> None:
        self.runtime = "2027.0.2"
        self.assertTrue(self.check())

    def test_installer_name_must_carry_the_version(self) -> None:
        renamed = self.exe.with_name("RaatikDesk-2027.0.2-install.exe")
        shutil.move(self.exe, renamed)
        self.resources[renamed.name] = resource()
        self.exe = renamed
        self.assertTrue(self.check())


class SidecarTests(GateTestCase):
    def test_sidecar_describes_the_final_installer(self) -> None:
        path = Path(self.tempdir.name) / "release.json"

        gate.write_sidecar(path, self.exe, VERSION, "a" * 40)

        sidecar = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(
            list(sidecar),
            ["schema", "appId", "platform", "version", "releaseDate", "sizeBytes", "sha256", "sourceCommit"],
        )
        self.assertEqual(sidecar["sizeBytes"], 0x100)
        self.assertEqual(sidecar["sha256"], hashlib.sha256(self.exe.read_bytes()).hexdigest())
        self.assertRegex(sidecar["releaseDate"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")

    def test_a_short_commit_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            gate.write_sidecar(Path(self.tempdir.name) / "r.json", self.exe, VERSION, "abc123")


if __name__ == "__main__":
    unittest.main()
