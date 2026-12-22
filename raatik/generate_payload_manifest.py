#!/usr/bin/env python3
"""Write raatik-payload.json into the Release directory before it is packed (UP-C02).

The update worker compares the extracted installer with this inventory, so it must
list every file of the directory except itself. The packer packs the whole
directory, so anything that looks like configuration, history, a secret or user
data fails the build instead of being shipped.
"""
import argparse
import hashlib
import json
import os
import re
import sys
from pathlib import Path

MANIFEST_NAME = "raatik-payload.json"
VERSION_PATTERN = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)")
FORBIDDEN_SUFFIXES = (".toml", ".env", ".db", ".sqlite", ".sqlite3", ".log", ".pem", ".pfx", ".key")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def collect_files(release_dir: Path) -> list[dict]:
    files = []
    for folder, directories, names in os.walk(release_dir):
        for name in directories + names:
            path = Path(folder, name)
            if path.is_symlink() or (hasattr(os.path, "isjunction") and os.path.isjunction(path)):
                raise ValueError(f"links are not allowed in the payload: {path}")
        for name in names:
            path = Path(folder, name)
            relative = path.relative_to(release_dir).as_posix()
            if relative == MANIFEST_NAME:
                continue
            if name.lower().endswith(FORBIDDEN_SUFFIXES):
                raise ValueError(f"configuration, history or secret file in the payload: {relative}")
            files.append({"path": relative, "sizeBytes": path.stat().st_size, "sha256": sha256_file(path)})
    # Ordinal order of the relative path.
    return sorted(files, key=lambda entry: entry["path"])


def write_manifest(release_dir: Path, version: str) -> Path:
    if not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"version must be X.Y.Z without leading zeros: {version}")
    files = collect_files(release_dir)
    if not files:
        raise ValueError(f"nothing to inventory in {release_dir}")
    path = release_dir / MANIFEST_NAME
    manifest = {"schema": 1, "version": version, "files": files}
    path.write_text(json.dumps(manifest, indent=1), encoding="utf-8")
    return path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release-dir", type=Path, required=True)
    parser.add_argument("--version", required=True)
    args = parser.parse_args()
    try:
        path = write_manifest(args.release_dir, args.version)
    except (OSError, ValueError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print(f"OK: wrote {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
