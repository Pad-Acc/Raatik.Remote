# Merge-only Windows test build (upstream 1.5.5)

The comparison point for Tasks 6–9. Not published, not installed, not executed.

| Item | Value |
|---|---|
| Commit | `b552ea1ee3eef55efa7f37a75a55aa9007924d05` |
| `raatik-check` | run 50931983006, success (hbb_common 113 passed; root crate 341 passed) |
| `raatik-windows` | run 50936349755, success |
| Artifact | `raatikdesk-windows-x86_64` |
| File | `RaatikDesk-2027.0.1-install.exe`, 26,069,504 bytes |
| SHA-256 | `b63414f8cd337eb1ae0175af234d06111a5383f318b83645524cbdd310677447` |
| Local copy | `D:\DevCache\tmp\raatik-windows-t5\` |

## Gates

- `flutter pub get --enforce-lockfile`: passed (first CI run of this step in the Windows job).
- `verify_windows_icons.py --release-dir`: `OK: Windows icons match canonical sources`
- `verify_manifest_uac.py --exe`: `OK: raatikdesk.exe runs asInvoker (connection manager can start)`
- `no_leak_gate.py`, `raatikdesk.exe`: `OK: no brand leak`
- `no_leak_gate.py`, installer: `OK: 4 sentinel(s) only`. No change to the allowlist or to `SENTINEL_ALLOWANCE`.

## The four installer hits

Found by running the gate's own pattern over the downloaded file (offsets are for this build):

| Offset | What it is |
|---|---|
| 54991 | `rustdesk` 8-byte comparison constant in the packer's code (`bin_reader.rs`) |
| 55280 | second such constant (`bin_reader.rs`) |
| 393666 | `data.bin` start marker, before `.\desktop_drop_plugin.dll` |
| 25656358 | `data.bin` end marker, before `.\raatikdesk.exe` |

The other matches are allowlisted: `rustdesk-verified-`, `librustdesk.dll`, `RuntimeBroker_rustdesk.exe`.
