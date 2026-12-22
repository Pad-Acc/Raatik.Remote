#!/usr/bin/env python3
"""Fail unless every place that names the RaatikDesk version says the same X.Y.Z (UP-C02).

Before a build:
    python raatik/verify_release_version.py --version X.Y.Z --sources-only

After packaging, which can also write the publish sidecar for that exact installer:
    python raatik/verify_release_version.py --version X.Y.Z --exe <packed> --runner <runner>
        [--sidecar <path> --source-commit <40 hex>]

--runner is executed (--version): pass only the runner this build just made.
"""
import argparse
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

VERSION_PATTERN = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)")
WORKFLOW = ".github/workflows/raatik-windows.yml"
GENERATED = "src/version.rs"  # written by build.rs from Cargo.toml, not committed
MACHINE_AMD64 = 0x8664

# (file, pattern, what it names); every pattern must match exactly once.
SOURCES = (
    ("Cargo.toml", r'^\[package\][^\[]*?^version\s*=\s*"([^"]*)"', "package version"),
    ("libs/portable/Cargo.toml", r'^\[package\][^\[]*?^version\s*=\s*"([^"]*)"', "packer version"),
    ("Cargo.lock", r'^name = "rustdesk"\nversion = "([^"]*)"', "locked package version"),
    ("Cargo.lock", r'^name = "rustdesk-portable-packer"\nversion = "([^"]*)"', "locked packer version"),
    ("flutter/pubspec.yaml", r"^version:\s*([^+\s]*)\+\d+\s*$", "version before +buildNumber"),
    (WORKFLOW, r'^\s+VERSION:\s*"([^"]*)"', "VERSION"),
    (GENERATED, r'^pub const VERSION: &str = "([^"]*)";', "crate::VERSION"),
)


def _find_sources(root: Path, built: bool):
    found, errors = [], []
    for relative, pattern, what in SOURCES:
        path = root / relative
        if not path.is_file():
            if relative != GENERATED or built:
                errors.append(f"{relative}: missing")
            continue
        text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
        values = re.findall(pattern, text, re.MULTILINE)
        if len(values) != 1:
            errors.append(f"{relative}: expected one {what}, found {len(values)}")
            continue
        found.append((f"{relative} ({what})", values[0]))
    return found, errors


def source_versions(root: Path, built: bool = False) -> list[tuple[str, str]]:
    return _find_sources(root, built)[0]


def check_sources(root: Path, version: str, built: bool = False) -> list[str]:
    if not VERSION_PATTERN.fullmatch(version):
        return [f"version must be X.Y.Z without leading zeros: {version}"]
    found, errors = _find_sources(root, built)
    errors.extend(f"{where} is {value}, expected {version}" for where, value in found if value != version)
    return errors


def read_machine(path: Path) -> int:
    with path.open("rb") as stream:
        header = stream.read(0x40)
        if len(header) < 0x40 or header[:2] != b"MZ":
            return 0
        stream.seek(struct.unpack_from("<I", header, 0x3C)[0])
        pe = stream.read(6)
    return struct.unpack_from("<H", pe, 4)[0] if len(pe) == 6 and pe[:4] == b"PE\0\0" else 0


def read_version_resource(path: Path) -> dict:
    # The path travels in the environment, so it is never parsed as PowerShell.
    script = (
        "(Get-Item -LiteralPath $env:RAATIK_PE).VersionInfo | "
        "Select-Object ProductName,ProductVersion,FileMajorPart,FileMinorPart,FileBuildPart | "
        "ConvertTo-Json -Compress"
    )
    result = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
        env={**os.environ, "RAATIK_PE": str(path.resolve())},
        capture_output=True, text=True, check=True, timeout=120,
    )
    return json.loads(result.stdout)


def run_runner_version(path: Path) -> str:
    result = subprocess.run(
        [str(path.resolve()), "--version"], capture_output=True, text=True, check=True, timeout=120,
    )
    lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    return lines[-1] if lines else ""


def check_binary(path: Path, version: str, read_resource=read_version_resource) -> list[str]:
    if not path.is_file():
        return [f"{path.name}: not found"]
    if read_machine(path) != MACHINE_AMD64:
        return [f"{path.name}: not an x64 executable"]
    info = read_resource(path)
    errors = []
    if info.get("ProductName") != "RaatikDesk":
        errors.append(f"{path.name}: ProductName is {info.get('ProductName')!r}")
    parts = ".".join(str(info.get(key)) for key in ("FileMajorPart", "FileMinorPart", "FileBuildPart"))
    if parts != version:
        errors.append(f"{path.name}: FileVersion is {parts}, expected {version}")
    # The Flutter runner writes X.Y.Z+build, the packer X.Y.Z (or X.Y.Z.0).
    product = str(info.get("ProductVersion"))
    if not re.fullmatch(re.escape(version) + r"(\.0)?(\+[0-9A-Za-z.\-]+)?", product):
        errors.append(f"{path.name}: ProductVersion is {product}, expected {version}")
    return errors


def check_release(root: Path, version: str, exe: Path, runner: Path,
                  read_resource=read_version_resource, run_version=run_runner_version) -> list[str]:
    errors = check_sources(root, version, built=True)
    if exe.name != f"RaatikDesk-{version}-install.exe":
        errors.append(f"{exe.name}: the installer must be named RaatikDesk-{version}-install.exe")
    errors.extend(check_binary(exe, version, read_resource))
    runner_errors = check_binary(runner, version, read_resource)
    errors.extend(runner_errors)
    if not runner_errors:
        runtime = run_version(runner)
        if runtime != version:
            errors.append(f"{runner.name} --version prints {runtime!r}, expected {version}")
    return errors


def write_sidecar(path: Path, exe: Path, version: str, source_commit: str) -> None:
    if not re.fullmatch(r"[0-9a-f]{40}", source_commit):
        raise ValueError("--source-commit must be 40 lowercase hex digits")
    content = exe.read_bytes()
    sidecar = {
        "schema": 1,
        "appId": "RaatikDesk",
        "platform": "windows-x86_64",
        "version": version,
        "releaseDate": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "sizeBytes": len(content),
        "sha256": hashlib.sha256(content).hexdigest(),
        "sourceCommit": source_commit,
    }
    path.write_text(json.dumps(sidecar, indent=2), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--version", required=True)
    parser.add_argument("--sources-only", action="store_true")
    parser.add_argument("--exe", type=Path, help="packed RaatikDesk-X.Y.Z-install.exe")
    parser.add_argument("--runner", type=Path, help="raatikdesk.exe of the same build")
    parser.add_argument("--sidecar", type=Path, help="write the publish sidecar here when everything passes")
    parser.add_argument("--source-commit")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args()
    if args.sources_only:
        if args.exe or args.runner or args.sidecar:
            parser.error("--sources-only takes no binaries and writes no sidecar")
    elif not (args.exe and args.runner):
        parser.error("--exe and --runner are required without --sources-only")
    if bool(args.sidecar) != bool(args.source_commit):
        parser.error("--sidecar and --source-commit go together")

    try:
        if args.sources_only:
            errors = check_sources(args.root, args.version)
        else:
            errors = check_release(args.root, args.version, args.exe, args.runner)
        if not errors and args.sidecar:
            write_sidecar(args.sidecar, args.exe, args.version, args.source_commit)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        errors = [str(error)]

    if errors:
        for error in errors:
            print(f"FAIL: {error}", file=sys.stderr)
        return 1

    for where, value in source_versions(args.root, built=not args.sources_only):
        print(f"  {value}  {where}")
    print(f"OK: RaatikDesk {args.version} everywhere checked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
