# RaatikDesk: upstream 1.5.5, installed-only mode, weak-network tuning, updates — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring RaatikDesk from its upstream-1.4.9 base to upstream 1.5.5, make it work only when installed with its Windows service running, tune it and the relay server for slow and unstable Iranian links, and add the in-app update prompt so later releases reach customers.

**Architecture:** One new branch carries a real merge of upstream tag `1.5.5`; fork behaviour is added afterwards as small dependency-free modules under `src/raatik/` and `flutter/lib/raatik/`, called from upstream files by one-line hooks so later merges stay cheap. The relay host gets a two-line kernel TCP change. The update feature is the existing 2026-11-08 plan, executed last with the corrections listed in Task 11.

**Tech Stack:** Rust 1.75, Flutter 3.24.5 (release build) / 3.22.3 (bridge generation and local widget tests), flutter_rust_bridge 1.80.1, cargo-expand 1.0.95, LLVM 15.0.6, GitHub Actions (`raatik-check.yml`, `raatik-windows.yml`), Ubuntu 24.04 host with Docker (`hbbs`/`hbbr` 1.1.16).

**Spec:** There is no separate spec. The section "Decisions and evidence" below is the spec for Tasks 1–10. Task 11 uses `docs/superpowers/plans/2026-11-08-raatikdesk-updates.md` with its contract `docs/superpowers/specs/2026-11-08-raatikdesk-update-contract.md`.

## Decisions and evidence (2026-12-21/22, owner-approved)

**Owner decisions**
- Merge everything important from upstream; the choice of what is left to the executor. Decision taken: full merge of tag `1.5.5`, because the Windows security fixes depend on upstream's new `libs/base` crate and IPC split and cannot be cherry-picked.
- The app must work only when installed and only while its Windows service runs. The owner cannot ask support staff or customers diagnostic questions, so the unsupported run modes are removed instead of diagnosed.
- Apply every weak-network measure that is really effective. At most 10 support sessions run at once, so relay capacity is not a constraint.
- Add the update prompt (2026-11-08 plan) as the last phase.
- **No compatibility with older builds is required (2026-12-22).** If the new build cannot work with a 2026.11.10 machine, the customer is told to remove the old build and install the new one. Spend no time testing or fixing old-to-new or new-to-old sessions, or installing over an old build.
- The product version must be shown clearly on the home page, so a customer can read it to the supporter.
- **No virtual machines and no second-machine testing by the executor (2026-12-22).** Real-machine checks are a short list the owner runs afterwards (Task 10). UI screenshots only where a layout cannot be judged otherwise, and few.
- Work on a new branch only. **Do not create a git worktree.** Use cheap-model subagents (sonnet/haiku) for code reading.

**Measured on the relay host, 2026-12-21 (hbbr logs)**
- 2026-11: 767 relay sessions, 516 lasting ≥60 s, 115 of those (22%) followed by a reconnect of the same address pair within 3 minutes, 184 shorter than 15 s, 46 closed with a network error.
- 2026-12 (to the 21st): 785 sessions, 469 long, 169 (36%) reconnects, 242 short, 66 closed with an error (54 `Timeout`).
- 165 registered peers; 3159 `IP change` lines in December. Host TCP: `cubic`, `tcp_slow_start_after_idle=1`, `tcp_bbr` module present but not loaded. hbbr limits (`LIMIT_SPEED` 32 Mb/s, `SINGLE_BANDWIDTH` 128 Mb/s) are far above any customer link.
- The reconnect percentage is an upper bound: it also counts reconnects the supporter made on purpose.

**Read from code**
- Fork point `6c578292e` (1.4.9, 2026-07-06). Tag `1.5.5` = `c8fcee54f`. Fork HEAD `02ee76877` on `raatik/ui-numbers-rtl`, which is the release line (all `raatik-windows` builds since 2026-10-03).
- The fork changed no transport, QoS, codec, input or service code. UDP and IPv6 hole punching are off for any rendezvous server that is not `*.rustdesk.com`, so sessions use TCP punch, then relay.
- Input reaches Windows through `SendInput`. When the server process is SYSTEM (installed service) it reaches elevated windows and the UAC desktop. A non-elevated server is blocked silently by Windows (UIPI); Windows does not report that block through `SendInput`'s return value or `GetLastError`, so it cannot be logged.
- `stop-service` is an option meaning "service removed on purpose". Nothing in the UI looks at the real Windows service state. With the service down, the main window starts an in-process, non-SYSTEM server.
- `check_if_retry` refuses to auto-retry any error text containing "failed"; `Client::start` produces exactly such texts for rendezvous and relay connect failures.
- OSS hbbs 1.1.16 answers `RegisterPk` over TCP with `NOT_SUPPORT` and only tracks peers registered over UDP. **Registration over TCP (`disable-udp`) would make every client unreachable; it is not part of this plan.**
- Update checks are disabled in the fork on purpose (`common::check_software_update`, `updater.rs::check_update`). Upstream 1.5.5 only accepts updates signed with its own key from `github.com/rustdesk`, so the fork keeps its own update path.

**Not done, and why**
- Default keyboard mode stays as is: not shown to be a cause, and Translate mode breaks shortcuts.
- `ALWAYS_USE_RELAY`, longer session timeouts, changed hbbr limits: no evidence of benefit.
- Removing the customer's wallpaper by default: the restore happens only when the server process exits cleanly, so a crash would leave the customer without a wallpaper.
- Logging failed `SendInput` calls: Windows does not expose the failure (see above). A session-context log line replaces it.

## Global Constraints

- Platform that matters: Windows x86_64, desktop Flutter client. Do not spend effort on Linux/macOS/mobile beyond keeping them compiling.
- Repos: **R** = `D:\Projects\RAATIK\RaatikRemote\rustdesk`, **H** = `R\libs\hbb_common` (submodule), **I** = `D:\Projects\RAATIK\RaatikInfrastructure`, **W** = `D:\Projects\RAATIK\1_Main\AutoFi.Web.V3\AutoFiWebV3`, **A** = `D:\Projects\RAATIK\1_Main\AutoFi`.
- Branches: R `raatik/2026.12-upstream-1.5.5` (from `raatik/ui-numbers-rtl`), H `raatik/1.5.5` (from `4aa4ed2`), I `ops/rustdesk-net-tuning`. No worktrees in any repo.
- Remotes: push only to `raatik` (`Pad-Acc/Raatik.Remote`, `Pad-Acc/hbb_common`). **Never push to `origin`** (upstream rustdesk).
- Authorized by the owner: Task 1 on the production host; creating and pushing the branches above; dispatching `raatik-check` and `raatik-windows` for test builds. **Not authorized, ask first:** publishing or sending a build to customers, deploying Web V3, creating the Drive site, restarting or recreating `hbbs`/`hbbr`, anything else on the production host, pushing I.
- Toolchain pins stay: Rust 1.75, Flutter 3.24.5 / 3.22.3, FRB 1.80.1, cargo-expand 1.0.95, LLVM 15.0.6. Generated bridge files are never committed.
- The main exe manifest stays `asInvoker` (`raatik/verify_manifest_uac.py`). Never make `raatikdesk.exe` `requireAdministrator`.
- Languages: `en` and `fa` only, default `fa`. No "RustDesk" or `rustdesk.com` in anything a user sees (`raatik/no_leak_gate.py`, lang tests).
- Follow `AGENTS.md` in R (no `unwrap`/`expect` in production code, no nested Tokio runtimes, smallest diff, no formatting-only changes).
- New fork logic lives in `src/raatik/*.rs` and `flutter/lib/raatik/**`. Modules named in this plan as "std-only" must not import any crate, so they can be tested with `rustc` alone.
- Product version for the first build from this branch: `2027.0.1`, identical in `Cargo.toml`, `libs/portable/Cargo.toml`, `flutter/pubspec.yaml` and the `VERSION:` lines of `raatik-windows.yml`, `flutter-build.yml`, `playground.yml`.
- Persian UI copy: reuse existing keys ("Service is not running" → «سرویس اجرا نشده», "Start service" → «اجرای سرویس»). No new user-facing strings in Tasks 6–9.
- Production host: preserve `/opt/rustdesk`, host networking, TCP 21115–21119, UDP 21116. Never print secret values. Record host changes in `I/docs/action-log.md`.

- **Drive C: has 12 GB free and must not be used.** Every tool, cache, download, temporary file and build output of this plan goes on drive D: (500 GB free). Already on D: through junctions or settings: `~\.cargo`, `~\.rustup`, `PUB_CACHE` (`D:\Android\pub-cache`), Flutter 3.22.3 (`D:\Toolchains\Flutter\3.22.3`). Not on D: by default, and therefore set explicitly in Task 0: `TEMP`/`TMP`, vcpkg's binary and registry caches, LLVM.
- Never start anything that shows a Windows elevation (UAC) prompt on this workstation; nobody is there to answer it and the command would hang. Never change the workstation's VPN or proxy state.

**How tests run on this workstation**
- std-only Rust module: `rustc +1.75.0 --edition 2021 --test src/raatik/<name>.rs -o "$TEMP/<name>_test.exe" && "$TEMP/<name>_test.exe"`.
- Full crate (`--features flutter`): **if Task 0 succeeded**, dot-source `raatik/dev/local-build-env.ps1`, then `cargo +1.75.0 check --features flutter --lib` or `cargo +1.75.0 test --features flutter --lib <filter>`. After any change to `src/flutter_ffi.rs`, run `raatik/dev/generate-bridge.ps1` first. **If Task 0 was given up**, these run only in `raatik-check.yml` on GitHub.
- H tests: `cargo +1.75.0 test -p hbb_common --lib` from R.
- Flutter widget tests: from `R\flutter`, `D:\Toolchains\Flutter\3.22.3\bin\flutter test --no-pub test/<file>`. Known baseline failure, not to be fixed here: `raatik_settings_icon_test.dart` ("Settings ActionIcon uses Icons.settings").
- Python gates: `python raatik/test_verify_manifest_uac.py`, `python raatik/test_verify_windows_icons.py`.
- CI: `gh workflow run <file> -R Pad-Acc/Raatik.Remote --ref raatik/2026.12-upstream-1.5.5`, then `gh run watch`.

## Review Focus

1. **Service registered but stopped, disabled, or the UAC prompt declined**: the home page must stay on the gate, show the failed state after the wait, never start an in-process server, and recover when the service starts. Pinned in Task 7 tests; row S2 of the owner's check list (Task 10) covers the real machine.
2. **The app window opened in the first seconds after Windows starts**, while the service is running but its server process is not reachable yet: the customer must not see «سرویس اجرا نشده»; the page shows "connecting" and becomes ready without a click. Pinned in Task 7 tests (running service + `notReady` → connecting); row S4 of the owner's check list covers the real machine.
3. **Wrong key or wrong server while auto-retry is on**: `Failed to secure tcp` and `Key mismatch` must not be retried, and a retry loop must always leave the user a way to close. Pinned in Task 9 tests.
4. **The downloaded installer started with `--update` on a machine where the installed exe is missing or mid-replacement**: the installed-only rule must not turn that launch into the install page. Pinned in Task 6 tests (`has_args` rows).
5. **The version on the home page differing from the installer the customer downloaded** (today the app reports `2026.7.1` while the installer is named `2026.11.10`): the customer would read the wrong number to the supporter. Pinned in Task 7B tests; row G2 of the owner's check list covers the real machine.

---

### Task 0: Local Rust compile and test loop on drive D: (no installer build)

Purpose: after the merge (Task 4) there will be several rounds of compile errors. A round on GitHub costs tens of minutes and build minutes; a local round costs a few minutes once the first build exists. This task sets up only the Rust side: compile, link and run `cargo test --features flutter --lib`. It does **not** set up the Flutter Windows build or the installer; those stay on GitHub, and the app still cannot be started on this workstation.

**Order and timing:** start right after Task 2 Step 2 (the branch exists). The long steps (downloads, vcpkg build, first cargo build) run in the background while Tasks 1, 2 Step 3 and 3 go on. Task 4 may start before this task is finished; it then uses GitHub until the local loop is ready.

**Files:**
- Create: `raatik/dev/local-build-env.ps1`, `raatik/dev/generate-bridge.ps1`, `raatik/dev/README.md`
- Create: `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/local-toolchain.md`
- Outside the repo, all on D: `D:\Toolchains\LLVM-15.0.6`, `D:\DevCache\vcpkg`, `D:\DevCache\vcpkg-archives`, `D:\DevCache\vcpkg-registries`, `D:\DevCache\tmp`, `D:\DevCache\rd-1.5.5-pristine`

**Interfaces:**
- Produces: `raatik/dev/local-build-env.ps1` (dot-sourced; sets `VCPKG_ROOT=D:\DevCache\vcpkg`, `VCPKG_DEFAULT_BINARY_CACHE=D:\DevCache\vcpkg-archives`, `X_VCPKG_REGISTRIES_CACHE=D:\DevCache\vcpkg-registries`, `LIBCLANG_PATH=D:\Toolchains\LLVM-15.0.6\bin`, `TEMP` and `TMP` = `D:\DevCache\tmp`, puts `D:\Toolchains\Flutter\3.22.3\bin` and the LLVM `bin` first on `PATH`; changes nothing permanently). `raatik/dev/generate-bridge.ps1` (runs the same steps as the `generate-bridge` job of `raatik-windows.yml`, with `--llvm-path D:\Toolchains\LLVM-15.0.6`, and restores `flutter/pubspec.yaml` afterwards so `git status` shows no change). Later tasks use both scripts.

**Rules for this task**
- Waiting for a download or a compile is not a reason to stop; there is no clock limit. Expect several hours in total, most of it unattended.
- Give the task up only when one of these is true, and then continue the plan on GitHub as written:
  1. the same step still fails after three different fixes;
  2. a required download cannot be fetched after 5 attempts spread over at least one hour (write the URL into `local-toolchain.md`);
  3. free space on C: drops below 8 GB (measure before and after every step; if it drops, find and move what was written there before continuing);
  4. Task 5 is finished and the local loop still does not work.
- Downloads are kept (`D:\DevCache\vcpkg\downloads`, the binary cache), so a retry continues from the package that failed.
- Write every finished step, its duration and the C: and D: free space into `local-toolchain.md`, so the work can be resumed in another session.

- [x] **Step 1: Record the starting point.** Free space on C: and D:; `rustup toolchain list` shows `1.75.0-x86_64-pc-windows-msvc`; `vswhere -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath` prints a path (the MSVC tools; `vswhere` is under `C:\Program Files (x86)\Microsoft Visual Studio\Installer`). If no MSVC tools are found, give the task up at once (installing them needs elevation).
- [x] **Step 2: Write `local-build-env.ps1`** and create the D: folders it names. From here on every command of this task runs in a shell that dot-sourced it.
- [x] **Step 3: vcpkg.** Clone `https://github.com/microsoft/vcpkg` into `D:\DevCache\vcpkg` (a partial clone, `--filter=blob:none`, is enough and is smaller), check out `9e593bb18ea69cc5095e012465dcd675a822ed0d`, run `bootstrap-vcpkg.bat -disableMetrics`.
- [x] **Step 4: Export pristine upstream 1.5.5** as plain files (this is not a git worktree): `git -C R archive 1.5.5 | tar -x -C D:\DevCache\rd-1.5.5-pristine`, then `git -C R\libs\hbb_common archive 4aa4ed26519b15ede45ca3fa5b955c687b4cd3ae | tar -x -C D:\DevCache\rd-1.5.5-pristine\libs\hbb_common`. It serves two purposes: its `vcpkg.json` is the manifest the merged tree will have, and compiling it proves the toolchain independently of the merge.
- [x] **Step 5: Native libraries (background, the longest step).** In `D:\DevCache\rd-1.5.5-pristine`: `vcpkg install --triplet x64-windows-static --x-install-root="$env:VCPKG_ROOT\installed" --clean-after-build`, with `VCPKG_DEFAULT_HOST_TRIPLET=x64-windows-static`, as the `cargo test` job of `raatik-check.yml` does. The manifest includes ffmpeg; vcpkg downloads its own cmake, ninja, nasm, perl and msys2 into `D:\DevCache\vcpkg\downloads`.
- [x] **Step 6: LLVM 15.0.6 without an installer run.** Download `https://github.com/llvm/llvm-project/releases/download/llvmorg-15.0.6/LLVM-15.0.6-win64.exe` to `D:\DevCache\tmp`. Do not execute it (it asks for elevation). Extract it with the 7-Zip that vcpkg provides (`vcpkg fetch 7zip` prints its path) into `D:\Toolchains\LLVM-15.0.6`. Done when `D:\Toolchains\LLVM-15.0.6\bin\libclang.dll` exists.
- [x] **Step 7: Bridge tools.** `cargo +1.75.0 install cargo-expand --version 1.0.95 --locked` and `cargo +1.75.0 install flutter_rust_bridge_codegen --version 1.80.1 --features uuid --locked` (they land in `D:\DevCache\cargo\bin` through the junction).
- [x] **Step 8: Write `generate-bridge.ps1`** and run it in the pristine export (it takes the repository root as a parameter). Done when `src\bridge_generated.rs` and `flutter\lib\generated_bridge.dart` exist there.
- [x] **Step 9: Prove the loop on pristine upstream (background).** In the pristine export, with `CARGO_TARGET_DIR` set to `R\target` so the compiled dependencies are reused by the fork later: `cargo +1.75.0 test --features flutter --lib video_qos`. Expected: it compiles, links and the `video_qos` tests pass. One filtered run is the whole proof; do not run the full suite here.
- [x] **Step 10: Document and commit.** `raatik/dev/README.md`: what the two scripts do, the D: folders, how to delete everything again. `local-toolchain.md`: versions, durations, free space before and after on C: and D:, and the result of Step 9 (or the reason the task was given up). Commit the three `raatik/dev` files and the evidence file: `build: local Rust compile and test loop on drive D`. Delete `D:\DevCache\rd-1.5.5-pristine` after Task 5; keep it until then to tell "the toolchain is broken" apart from "the merge is broken".

---

### Task 1: Relay host TCP tuning and a repeatable relay statistics script

**Files:**
- Create: `I/scripts/rustdesk-relay-stats.sh`
- Modify: `I/docs/action-log.md` (new dated entry at the end)
- Modify: `D:\Projects\RAATIK\RaatikRemote\README.md` (section 1: the host now runs every RAATIK service, 16 GB RAM, swap present; link to I)
- Host files: `/etc/sysctl.d/90-raatik-net.conf`, `/etc/modules-load.d/raatik-bbr.conf`

**Interfaces:**
- Produces: `rustdesk-relay-stats.sh` prints one line per month: `month sessions long(>=60s) reconnect_within_3min pct short(<15s) closed_with_error`. Task 12 reuses it.
- Host access: `D:\Projects\RAATIK\RaatikRemote\provisioning\connect.sh '<command>'` or `connect.sh < script` (plink, pinned host key). A VPN on this workstation can make the host look down; check the route before diagnosing.

- [x] **Step 1: Branch I and add the statistics script.** `git -C I switch -c ops/rustdesk-net-tuning`. The script is read-only and must pass `bash lint/run-lint.sh`:

```bash
#!/usr/bin/env bash
# Read-only: monthly relay-session statistics from the hbbr container log.
set -Eeuo pipefail
docker logs hbbr 2>&1 | awk '
function ts(d,t,  a,b){ split(d,a,"-"); split(t,b,":"); return mktime(a[1]" "a[2]" "a[3]" "b[1]" "b[2]" "int(b[3])) }
function ip(a,  x){ x=a; sub(/\]:[0-9]+$/,"",x); sub(/^\[::ffff:/,"",x); sub(/:[0-9]+$/,"",x); return x }
/New relay request/ { first[$(NF-2)]=ip($NF) }
/got paired/ { d=substr($1,2); uuid=$(NF-4); addr=$(NF-2); a=first[uuid]; b=ip(addr); key=(a<b)?a"|"b:b"|"a
  now=ts(d,$2); m=substr(d,1,7)
  if((key in lastclose) && lastdur[key]>=60 && now-lastclose[key]<=180) re[m]++
  pk[addr]=key; st[addr]=now; mm[addr]=m; delete first[uuid] }
/Relay of .* closed/ { d=substr($1,2); for(i=1;i<=NF;i++) if($i=="of") addr=$(i+1)
  if(addr in st){ k=pk[addr]; now=ts(d,$2); dur=now-st[addr]; m=mm[addr]; lastclose[k]=now; lastdur[k]=dur
    n[m]++; if(dur>=60) long[m]++; if(dur<15) short[m]++; if($0 ~ /closed: /) err[m]++; delete st[addr] } }
END { print "month sessions long(>=60s) reconnect_within_3min pct short(<15s) closed_with_error"
  for(m in n) printf "%s %d %d %d %.0f%% %d %d\n", m, n[m], long[m], re[m], (long[m]?100*re[m]/long[m]:0), short[m], err[m] | "sort" }'
```

- [x] **Step 2: Run it against the host and check the baseline.** `connect.sh < I/scripts/rustdesk-relay-stats.sh`. Expected line for the closed month: `2026-11 767 516 115 22% 184 46`. A different November line means the script is wrong; fix it before going on.
- [x] **Step 3: Record the values to be changed.** `connect.sh 'sysctl net.ipv4.tcp_congestion_control net.ipv4.tcp_slow_start_after_idle; lsmod | grep -c tcp_bbr'`. Expected: `cubic`, `1`, `0`. Also run `I/scripts/00-discover.sh` as I's `AGENTS.md` requires before a mutating host step.
- [x] **Step 4: Apply.** On the host: write `/etc/modules-load.d/raatik-bbr.conf` containing `tcp_bbr`; write `/etc/sysctl.d/90-raatik-net.conf` containing `net.ipv4.tcp_congestion_control = bbr` and `net.ipv4.tcp_slow_start_after_idle = 0`; then `sudo modprobe tcp_bbr && sudo sysctl --system`. Do not restart or recreate any container (recreating `hbbr` would erase the log the statistics come from). Do not change `net.core.default_qdisc`.
- [x] **Step 5: Verify.** `sysctl net.ipv4.tcp_congestion_control net.ipv4.tcp_slow_start_after_idle` prints `bbr` and `0`. `docker ps --format '{{.Names}} {{.Status}}'` shows every container still `Up` with its earlier uptime. After the next support session starts, `ss -tin 'sport = :21117' | grep -c bbr` is ≥ 1 (existing connections keep `cubic`; only new ones use `bbr`). If no session is live, record that this check is pending.
- [x] **Step 6: Document and commit.** Append to `I/docs/action-log.md`: date, the two files, old and new values, the rollback (`sudo rm /etc/sysctl.d/90-raatik-net.conf /etc/modules-load.d/raatik-bbr.conf && sudo sysctl -w net.ipv4.tcp_congestion_control=cubic net.ipv4.tcp_slow_start_after_idle=1`), the baseline lines from Step 2, and what was not checked. Update the stale host description in `RaatikRemote\README.md`. `git -C I add scripts/rustdesk-relay-stats.sh docs/action-log.md && git -C I commit -m "ops: enable BBR on the relay host and add relay statistics"`. Do not push I.

---

### Task 2: Branch, preserve the owner's pending documents, record the baseline

**Files:**
- Modify (commit as they are): `AGENTS.md`, `raatik/design/SCREENS.md`, the untracked `docs/superpowers/plans/2026-11-08-*`, `docs/superpowers/specs/2026-11-08-*`, `raatik/design/prototypes/`
- Create: `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/baseline.md`

**Interfaces:**
- Produces: branch `raatik/2026.12-upstream-1.5.5` in R with a clean working tree; `baseline.md` listing which tests passed before the merge. Every later task compares against it.

- [x] **Step 1: Branch.** `git -C R switch -c raatik/2026.12-upstream-1.5.5` (from `raatik/ui-numbers-rtl` at `02ee76877`).
- [x] **Step 2: Commit the pending documents.** They are the owner's planning files, and Task 11 needs them; git refuses the merge while `AGENTS.md` is modified. `git add AGENTS.md raatik/design/SCREENS.md docs/superpowers raatik/design/prototypes && git commit -m "docs: keep the 2026-11-08 RaatikDesk plans, contracts and prototypes"`. Check first with `git status --short` that nothing else is staged and that no key or secret file is among them.
- [x] **Step 3: Record the baseline.** Run and write results (command, exit code, pass/fail counts) into `baseline.md`: H tests; the Flutter `raatik_*` widget tests with 3.22.3 (expected: all pass except the known one); the two Python gate tests. Commit: `docs: record the pre-merge test baseline`.

---

### Task 3: hbb_common on the 1.5.5 base

**Files:**
- H branch `raatik/1.5.5` created from `4aa4ed26519b15ede45ca3fa5b955c687b4cd3ae`
- Modify in H: `src/config.rs` (and `Cargo.toml` only if Step 3 says so)

**Interfaces:**
- Produces: H commit on `raatik/1.5.5`, pushed to `raatik`, carrying: `APP_NAME` "RaatikDesk", macOS `ORG` "ir.raatik", `RENDEZVOUS_SERVERS = &["remote.raatik.ir"]`, `RS_PUB_KEY = "Hl+uz02ouYRm03N9u9z9blRdHY0B9NYDPvqp7kYfcRs="`, `LINK_DOCS_HOME` and `LINK_DOCS_X11_REQUIRED` under `https://raatik.com`, and the six fork tests (`test_app_name_is_raatikdesk`, `test_org_is_raatik`, `test_rendezvous_server_is_raatik`, `test_rs_pub_key_is_raatik`, `test_help_links_point_to_raatik`, `test_no_rustdesk_urls_in_helper_links`). `APP_NAME` being non-"RustDesk" is what makes `is_custom_client()` true; Tasks 8 and 11 rely on it.

- [x] **Step 1: Create the branch.** `git -C H fetch origin && git -C H switch -c raatik/1.5.5 4aa4ed26519b15ede45ca3fa5b955c687b4cd3ae`.
- [x] **Step 2: Cherry-pick the fork commits** in this order: `d872071`, `65d4df5`, `4dcaccc`, `4700ebe`. In `4dcaccc`, `LINK_HEADLESS_LINUX_SUPPORT` no longer exists upstream: drop that hunk and its assertion from `test_help_links_point_to_raatik`. For `4700ebe` (enc_id sync in `Config::set`): keep it if it applies; if upstream already contains the same fix, drop the commit and keep only its tests that still pass.
- [x] **Step 3: Decide on `ede7468`** (drops the `webrtc` dev-dependency). Run `cargo +1.75.0 test -p hbb_common --lib` from R with the submodule on this branch. If it builds and passes, do not pick `ede7468`. If it fails only because of the `webrtc` dev-dependency on Rust 1.75, pick it.
- [x] **Step 4: Verify.** The same command passes, including the six fork tests. `git -C H grep -n -i "rustdesk.com" -- src/config.rs` shows only upstream API/admin hosts that the fork's `is_custom_client` audit (`raatik/is_custom_client_audit.md`) already lists; anything new gets the raatik.com rewrite.
- [x] **Step 5: Push.** `git -C H push raatik raatik/1.5.5`. Then put the submodule back on the commit R records (`git -C R submodule update`), so R's working tree is clean before Task 4. The new pointer and the `.gitmodules` branch line are set inside Task 4's merge.

---

### Task 4: Merge upstream tag `1.5.5` into R

**Files:** the 90 conflicted paths of `git merge 1.5.5`, plus `.github/workflows/raatik-check.yml` and `raatik-windows.yml`.

**Interfaces:**
- Consumes: H `raatik/1.5.5` from Task 3.
- Produces: one merge commit on `raatik/2026.12-upstream-1.5.5` whose tree compiles in CI. Later tasks name upstream symbols as they exist at `1.5.5`: `core_main()` in `src/core_main.rs`; `start_server(is_server: bool, no_server: bool)` and `start_gui_ipc()` in `src/server.rs`; `platform::is_installed()`, `is_self_service_running()`, `is_root()`, `is_elevated(None)`, `get_current_process_session_id()`, `install_service()` in `src/platform/windows.rs`; `Connection::send_logon_response_and_keep_alive` in `src/server/connection.rs`; `check_if_retry(msgtype, title, text, retry_for_relay)` in `src/client.rs`; `load_custom_client()` / `read_custom_client()` in `src/common.rs`; `updater.rs::check_update`.

- [x] **Step 1: Start the merge.** `git merge --no-ff --no-commit 1.5.5`. Merge the tag, not `origin/master`.
- [x] **Step 2: Resolve the mechanical conflicts by rule.**
  - `libs/hbb_common`: check out `raatik/1.5.5` from Task 3, set `branch = raatik/1.5.5` in `.gitmodules`, and `git add libs/hbb_common .gitmodules`.
  - 48 `src/lang/*.rs` files deleted by the fork and modified upstream, and `src/lang/pt_BR.rs`: keep them deleted (`git rm`). Delete language files upstream newly added (Urdu, Galician, Azerbaijani and any other not `en`, `fa`, `template`). `src/lang.rs` (5 hunks): keep the fork's version of `mod` list, `LANGS`, `resolve_lang` and tests; take from upstream only what is needed to compile.
  - `src/plugin/{callback_ext,manager,mod}.rs`: accept upstream's deletion. Remove every remaining `plugin_framework` reference the fork carried.
  - `flutter/windows/runner/resources/app_icon.ico`, `res/icon.ico`: keep the fork's.
  - Version-line conflicts (`Cargo.toml`, `libs/portable/Cargo.toml`, `flutter/pubspec.yaml`, `.github/workflows/flutter-build.yml`, `playground.yml`, `appimage/*.yml`, `res/PKGBUILD`, `res/rpm*.spec`): take upstream's structure and dependencies, set the version to `2027.0.1`, keep the fork's authors, description and resource metadata.
  - `Cargo.lock`, `flutter/pubspec.lock`: take upstream's (`git checkout --theirs`), then let `cargo +1.75.0 metadata --format-version 1 > /dev/null` rewrite only the workspace package entries. Do not run `cargo update`.
- [x] **Step 3: Resolve the Rust content conflicts.** Rule for every file: upstream's logic stays whole; the fork's change is re-applied on top.
  - `src/updater.rs`: take upstream; put the fork's custom-client early return back at the top of the rewritten `check_update` and keep `test_check_update_disabled_for_custom_client`. `common::check_software_update` keeps its early return.
  - `src/client.rs`: take upstream; remove the fork's use of `config::LINK_HEADLESS_LINUX_SUPPORT`; re-apply the raatik.com rewrite (commit `b59b54043`) to the new literal URLs (`SCRAP_X11_REF_URL` and the one near the end of the file).
  - `src/client/io_loop.rs` (3 hunks), `src/port_forward.rs` (5), `src/flutter_ffi.rs`, `src/ui_session_interface.rs`: keep upstream's structure and re-insert the fork's history hooks (`crate::raatik::*` calls). The history harness evidence in `docs/superpowers/evidence/2026-11-08-raatikdesk/acceptance.md` names the behaviours that must survive.
  - `src/ipc/auth.rs`, `src/platform/windows.rs`, `libs/portable/src/main.rs`: brand literals and `APP_PREFIX="raatikdesk"` only.
- [x] **Step 4: Resolve the Flutter content conflicts** (`dialog.dart`, `peer_card.dart`, `setting_widgets.dart`, `toolbar.dart`, `connection_page.dart`, `desktop_home_page.dart` 2 hunks, `desktop_setting_page.dart` 8, `remote_page.dart` 3, `remote_toolbar.dart` 2, `chat_model.dart`, `input_model.dart`, `model.dart`). Rule: the fork's layout, RTL and digit handling win; upstream's behaviour changes (new callbacks, new options, null-safety fixes, the keyboard-focus fix `61ddade04` in `remote_page.dart`) are carried into the fork's widgets. In `desktop_home_page.dart` `buildHelpCards`, do not take upstream's new `install_daemon_tip` card; Task 7 covers that state with the fork's gate. Read `raatik-desk-design` (project skill) before touching these files.
- [x] **Step 5: Port upstream's build changes to the fork's workflows.** `git diff 6c578292e 1.5.5 -- .github/workflows/flutter-build.yml .github/workflows/bridge.yml` shows what upstream changed for the Windows x64 job and the bridge job; apply the same to `raatik-windows.yml` and `raatik-check.yml` (at least `VCPKG_COMMIT_ID: 9e593bb18ea69cc5095e012465dcd675a822ed0d` and upstream's `VCPKG_CMAKE_VERSION`), keeping the fork's pins listed in Global Constraints and its `extended_text` downgrade step. Add `raatik/2026.12-upstream-1.5.5` to the push/pull-request branch filter of `raatik-check.yml`. Set `VERSION: "2027.0.1"` in `raatik-windows.yml`.
- [x] **Step 6: Check what cannot be compiled locally.** `git diff --check` is clean; `git grep -n "<<<<<<<\|>>>>>>>" -- . ':!docs'` prints nothing; the Flutter `raatik_*` widget tests give the Task 2 baseline result; H tests pass; the Python gate tests pass. In `src/common.rs` confirm `get_local_option` still returns "N" for `enable-udp-punch`, `enable-ipv6-punch` and (new) `enable-webrtc` when the rendezvous server is not public.
- [x] **Step 7: Commit and get CI green.** If Task 0's local loop is ready, first get `cargo +1.75.0 check --features flutter --lib` clean locally (regenerate the bridge with `raatik/dev/generate-bridge.ps1`, because `src/flutter_ffi.rs` changed) and fix the compile errors there, so GitHub is not used for compile rounds. Then `git commit` (message: `merge: upstream RustDesk 1.5.5`), `git push -u raatik raatik/2026.12-upstream-1.5.5`. `raatik-check` runs on push: `cargo test -p hbb_common --lib` and `cargo test --features flutter --lib` must pass, including the fork's lang, branding and history tests. Fix compile and test failures in follow-up commits on the branch (not by amending the merge). The lang test that requires a Persian value for every non-blank English key will fail here; that is Task 5.

---

### Task 5: Persian strings for upstream's new keys, and a clean test build

**Files:**
- Modify: `src/lang/fa.rs`, `src/lang/en.rs` only where upstream's new English value names RustDesk
- Create: `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/merge-build.md`

**Interfaces:**
- Produces: a green `raatik-check` run and a `raatik-windows` artifact `raatikdesk-windows-x86_64` (`RaatikDesk-2027.0.1-install.exe`) that passes the icon, UAC-manifest and brand-leak gates. This build is "merge only": it is the comparison point for Tasks 6–9.

- [x] **Step 1: List the missing translations.** Every key in `fa.rs` whose value is empty. Source text rule from `AGENTS.md`: the value in `en.rs` if non-empty, else the key itself.
- [x] **Step 2: Translate.** Fill only empty values; keep `{}` and escapes; do not translate `TCP`, `UDP`, `UAC`, `2FA`, `RDP`, `TLS`; write "RaatikDesk" wherever the source says RustDesk. Plain Persian a non-technical customer understands; follow the wording of existing entries for the same concept.
- [x] **Step 3: Verify in CI.** Push; `raatik-check` is green.
- [x] **Step 4: Build.** Dispatch `raatik-windows` on the branch. All post-build gates pass (`verify_windows_icons.py --release-dir`, `verify_manifest_uac.py --exe`, `no_leak_gate.py`). A brand-leak failure means a new upstream literal; rewrite it the way commits `e9047cb30` and `b59b54043` did.
- [x] **Step 5: Record and commit.** Write run ids, artifact name, its SHA-256 and gate results into `merge-build.md`. Commit: `feat(lang): Persian text for upstream 1.5.5 strings`.

---

### Task 6: Installed-only launch, SYSTEM-only serving, session context log

**Files:**
- Create: `src/raatik/launch_mode.rs` (std-only)
- Modify: `src/raatik/mod.rs` (`pub mod launch_mode;`), `src/core_main.rs`, `src/server.rs`, `src/server/connection.rs`, `flutter/lib/desktop/pages/install_page.dart`
- Test: inline `#[cfg(test)] mod tests` in `launch_mode.rs`; `flutter/test/raatik_install_page_test.dart`

**Interfaces:**
- Produces:
  - `pub fn must_show_install_page(installed: bool, has_args: bool, debug_build: bool) -> bool`
  - `pub fn may_serve_incoming(is_windows: bool, debug_build: bool, is_system: bool) -> bool`
  - `pub fn format_input_context(system: bool, elevated: Option<bool>, session: Option<u32>, installed: bool, service_running: bool, portable_service: bool) -> String`

- [x] **Step 1: Write the failing tests** in `launch_mode.rs`:

```rust
#[test] fn uninstalled_plain_launch_goes_to_install_page() { assert!(must_show_install_page(false, false, false)); }
#[test] fn installed_launch_is_normal() { assert!(!must_show_install_page(true, false, false)); }
#[test] fn launches_with_args_are_never_redirected() { assert!(!must_show_install_page(false, true, false)); } // --update, --silent-install, --cm, --install
#[test] fn debug_builds_are_exempt() { assert!(!must_show_install_page(false, false, true)); }
#[test] fn windows_release_serves_only_as_system() {
    assert!(!may_serve_incoming(true, false, false));
    assert!(may_serve_incoming(true, false, true));
}
#[test] fn debug_and_other_platforms_serve_as_before() {
    assert!(may_serve_incoming(true, true, false));
    assert!(may_serve_incoming(false, false, false));
}
#[test] fn input_context_line_is_stable() {
    assert_eq!(format_input_context(true, Some(true), Some(1), true, true, false),
        "raatik input-context: system=true elevated=true session=1 installed=true service=true portable_service=false");
    assert_eq!(format_input_context(false, None, None, false, false, false),
        "raatik input-context: system=false elevated=unknown session=unknown installed=false service=false portable_service=false");
}
```

- [x] **Step 2: Run them and see them fail.** `rustc +1.75.0 --edition 2021 --test src/raatik/launch_mode.rs -o "$TEMP/launch_mode_test.exe"` → compile error, functions not defined.
- [x] **Step 3: Implement the three functions.** Then the same command builds and `"$TEMP/launch_mode_test.exe"` reports 7 passed.
- [x] **Step 4: Wire `core_main()`** (Windows only, `#[cfg(windows)]`).
  - After upstream's `--noinstall` block has cleared `args`: if `must_show_install_page(platform::is_installed(), !args.is_empty(), cfg!(debug_assertions))`, push `--install` to both `args` and `flutter_args` (the same mechanism `click_setup` uses). Result: `--noinstall`, `--quick_support`, quick-support exe names and a plain launch of the unpacked exe all end on the install page.
  - Quick support is off in release builds: force `_is_quick_support = false` unless `cfg!(debug_assertions)` before `portable_service::client::set_quick_support(..)`, so the portable service is never started from an uninstalled copy.
  - In the `--server` branch: if `!may_serve_incoming(true, cfg!(debug_assertions), platform::is_root())`, log an error naming the reason and return without calling `start_server`.
- [x] **Step 5: Wire `start_server`** in `src/server.rs`. In the main-window path (`is_server == false`), when `ipc::connect` fails and `!may_serve_incoming(cfg!(windows), cfg!(debug_assertions), false)`: do not spawn `start_server(true, false)`; wait 1 s and try the connection again, the way the existing `no_server` branch re-spawns itself. The main window therefore never binds the main IPC listener (`start_gui_ipc`) and never starts `RendezvousMediator` in a release build on Windows.
- [x] **Step 6: Log the session context** in `Connection::send_logon_response_and_keep_alive`, right after `self.authorized = true`, Windows only: `log::info!("{}", crate::raatik::launch_mode::format_input_context(is_root(), is_elevated(None).ok(), get_current_process_session_id(), is_installed(), is_self_service_running(), portable_client::running()))`.
- [x] **Step 7: Remove "Run without install"** from `install_page.dart` (the `Offstage` + `OutlinedButton.icon` that calls `bind.installRunWithoutInstall()`). Test `raatik_install_page_test.dart` in the style of the existing source-assertion tests: the file `lib/desktop/pages/install_page.dart` must not contain `installRunWithoutInstall`. See it fail before the edit and pass after.
- [x] **Step 8: Verify and commit.** std-only tests pass locally; push; `raatik-check` green. Commit: `feat: run RaatikDesk only when installed and serve only as SYSTEM`.

---

### Task 7: The home gate follows the real Windows service state

**Files:**
- Modify: `src/flutter_ffi.rs`, `flutter/lib/raatik/home/service_gate.dart`, `flutter/lib/desktop/pages/desktop_home_page.dart`
- Test: `flutter/test/raatik_service_gate_test.dart`

**Interfaces:**
- Produces (Rust FFI; the Dart names follow from bridge generation):
  - `pub fn main_is_os_service_running() -> SyncReturn<bool>` — Windows: `platform::is_self_service_running()`; other platforms: `true`.
  - `pub fn main_repair_os_service()` — Windows: runs `platform::install_service()` on a new thread (it shows the UAC prompt, recreates and starts the service, then ends the calling process as it does today); other platforms: nothing.
- Produces (Dart):
  - `deriveRaatikServicePhase({required bool stopped, required bool osServiceRunning, required SvcStatus status, required bool startPending, required String? error})`
  - `String raatikGatedIdentifier(String value, {required bool blocked})` → `'—'` when blocked, else `value`.

- [x] **Step 1: Write the failing tests** in `raatik_service_gate_test.dart`:

```dart
test('OS service down blocks even when the network status says ready', () {
  expect(deriveRaatikServicePhase(stopped: false, osServiceRunning: false,
      status: SvcStatus.ready, startPending: false, error: null), RaatikServicePhase.stopped);
});
test('pressing start while the OS service is down shows starting', () {
  expect(deriveRaatikServicePhase(stopped: false, osServiceRunning: false,
      status: SvcStatus.notReady, startPending: true, error: null), RaatikServicePhase.starting);
});
test('a declined UAC prompt or a start timeout shows failed, not ready', () {
  expect(deriveRaatikServicePhase(stopped: false, osServiceRunning: false,
      status: SvcStatus.ready, startPending: false, error: 'timeout'), RaatikServicePhase.failed);
});
test('running service keeps the existing behaviour', () {
  expect(deriveRaatikServicePhase(stopped: false, osServiceRunning: true,
      status: SvcStatus.ready, startPending: false, error: null), RaatikServicePhase.ready);
});
test('running service whose server is not reachable yet shows connecting, not stopped', () {
  expect(deriveRaatikServicePhase(stopped: false, osServiceRunning: true,
      status: SvcStatus.notReady, startPending: false, error: null), RaatikServicePhase.connecting);
});
test('identifier is hidden while blocked', () {
  expect(raatikGatedIdentifier('123 456 789', blocked: true), '—');
  expect(raatikGatedIdentifier('123 456 789', blocked: false), '123 456 789');
});
```

- [x] **Step 2: Run and see them fail** (`flutter test --no-pub test/raatik_service_gate_test.dart`): unknown parameter `osServiceRunning`, undefined `raatikGatedIdentifier`.
- [x] **Step 3: Implement in `service_gate.dart`.** Order inside `deriveRaatikServicePhase`: `stopped` → stopped; non-empty `error` → failed; `startPending` → starting/connecting as today; `!osServiceRunning` → stopped; else the existing `status` switch. Update every existing call site and test to pass `osServiceRunning: true`.
- [x] **Step 4: Add the two FFI functions** in `src/flutter_ffi.rs`.
- [x] **Step 5: Wire `desktop_home_page.dart`.** Read `bind.mainIsOsServiceRunning()` in the existing 1 s poll into an `RxBool`; pass it to `deriveRaatikServicePhase`. In `_handleServiceStart`: when the OS service is down call `bind.mainRepairOsService()`, otherwise keep `start_service(true)`; the existing 12 s wait and error state stay. Render own ID and one-time password through `raatikGatedIdentifier(..., blocked: blocked)` at the places that read `model.serverId` and the password; the copy button copies nothing while blocked. The gate keeps its existing copy and layout (`RaatikHomeLayout(blocked:)`).
- [x] **Step 6: Verify and commit.** The gate tests and `raatik_home_layout_test.dart`, `raatik_rtl_home_test.dart`, `raatik_svc_status_poller_test.dart` pass locally; push; `raatik-check` green. Commit: `feat(home): block the home page while the Windows service is down`.

---

### Task 7B: The product version, clearly visible on the home page

**Files:**
- Create: `flutter/lib/raatik/home/version_badge.dart`
- Modify: `flutter/lib/raatik/home/home_layout.dart` (`RaatikHomeLayout`, `RaatikHomeCopy`), `flutter/lib/desktop/pages/desktop_home_page.dart`
- Test: `flutter/test/raatik_home_layout_test.dart`

**Interfaces:**
- Consumes: the existing FFI `bind.mainGetVersion()` (returns the root `Cargo.toml` version, which Task 4 sets to `2027.0.1`); `RaatikIdentifierText` from `flutter/lib/raatik/text/identifier_widgets.dart`.
- Produces:
  - `class RaatikVersionBadge extends StatelessWidget` with `const RaatikVersionBadge({super.key, required String version, required String label, required String copyTooltip})`. Root key `ValueKey('raatik-home-version')`; copy button key `ValueKey('raatik-home-version-copy')`.
  - `RaatikHomeLayout` gains `final String? version;`.
  - `RaatikHomeCopy` gains `versionLabel` (fa «نسخه», en "Version") and `copyVersionTooltip` (fa «کپی», en "Copy").

Design decisions (read the project skill `raatik-desk-design` and `raatik/design/DESIGN-SYSTEM.md` before writing the widget):
- Place: the first row of the home page, on the same line as the page title, at the opposite (end) side. It is outside the dimmed panels, so it stays at full opacity while the service gate blocks the page. When `showSectionTitles` is false the row still shows the badge alone.
- Text: «نسخه 2027.0.1». The number is rendered with `RaatikIdentifierText` (Latin digits, left-to-right), exactly as it appears in the installer file name. Size and weight of the card-title style, not a caption; the customer must be able to read it aloud.
- A copy button sits next to the number and copies only the number (`2027.0.1`).
- No badge when `version` is null or empty.

- [x] **Step 1: Write the failing tests** in `raatik_home_layout_test.dart`, using the file's existing pump helper:

```dart
testWidgets('home page shows the product version next to the title', (tester) async {
  await pumpHome(tester, version: '2027.0.1');
  expect(find.byKey(const ValueKey('raatik-home-version')), findsOneWidget);
  expect(find.textContaining('2027.0.1'), findsOneWidget);
  expect(find.text('نسخه'), findsOneWidget);
});
testWidgets('version stays fully visible while the service gate blocks the page', (tester) async {
  await pumpHome(tester, version: '2027.0.1', blocked: true);
  expect(find.descendant(of: find.byKey(const ValueKey('raatik-panels-opacity')),
      matching: find.byKey(const ValueKey('raatik-home-version'))), findsNothing);
  expect(find.byKey(const ValueKey('raatik-home-version')), findsOneWidget);
});
testWidgets('copy button copies only the number', (tester) async {
  await pumpHome(tester, version: '2027.0.1');
  await tester.tap(find.byKey(const ValueKey('raatik-home-version-copy')));
  expect((await Clipboard.getData('text/plain'))?.text, '2027.0.1');
});
testWidgets('no badge without a version', (tester) async {
  await pumpHome(tester, version: null);
  expect(find.byKey(const ValueKey('raatik-home-version')), findsNothing);
});
```

If the file's helper has another name or no `version`/`blocked` parameters, extend that helper; keep the four test names and assertions. The clipboard test uses the clipboard mock the existing identifier tests use (`raatik_identifier_widgets_test.dart`).

- [x] **Step 2: Run and see them fail.** `flutter test --no-pub test/raatik_home_layout_test.dart` → no widget with key `raatik-home-version`.
- [x] **Step 3: Implement** `RaatikVersionBadge`, the two copy strings, and the `version` parameter and title row in `RaatikHomeLayout`. Right-to-left layout: use directional alignment and padding only.
- [x] **Step 4: Feed it** from `desktop_home_page.dart`: read `bind.mainGetVersion()` once when the page is created and pass the result to `RaatikHomeLayout(version: ...)`. Also pass a sample value in `flutter/lib/preview/fake_home.dart`.
- [x] **Step 5: Verify and commit.** The four tests pass; `raatik_rtl_home_test.dart` and `raatik_responsive_matrix_test.dart` still pass (the title row must not overflow at the 800 px minimum window width). Commit: `feat(home): show the product version on the home page`.

---

### Task 8: Fork defaults for new connections

**Files:**
- Create: `src/raatik/defaults.rs` (std-only)
- Modify: `src/raatik/mod.rs`, `src/common.rs`
- Test: inline tests in `defaults.rs`; one test in `src/common.rs` `tests`

**Interfaces:**
- Produces: `pub const FORK_DEFAULT_DISPLAY_SETTINGS: &[(&str, &str)]` and, in `src/common.rs`, `fn apply_fork_defaults()`.

- [x] **Step 1: Write the failing test** in `defaults.rs`:

```rust
#[test] fn display_defaults_are_exactly_these() {
    assert_eq!(FORK_DEFAULT_DISPLAY_SETTINGS, &[("image_quality", "low"), ("disable_audio", "Y")]);
}
```

- [x] **Step 2: See it fail, add the constant, see it pass** with the `rustc --test` command.
- [x] **Step 3: Add the crate test** in `src/common.rs` tests (runs in CI): after `apply_fork_defaults()`, `config::DEFAULT_DISPLAY_SETTINGS.read()` holds `image_quality = low` and `disable_audio = Y`; calling it twice changes nothing; a value already present in the map is not overwritten.
- [x] **Step 4: Implement `apply_fork_defaults()`** (insert each pair only if the key is absent) and call it as the first statement of both `load_custom_client()` and `read_custom_client()`. A signed `custom.txt` processed afterwards still overrides it.
- [x] **Step 5: Verify and commit.** `raatik-check` green. Commit: `feat: ship low image quality and muted audio as defaults for new peers`.

Known limit, by design: peers already saved on a supporter's machine keep their stored quality. Do not use `OVERWRITE_DISPLAY_SETTINGS`; supporters must stay able to raise quality per session.

---

### Task 9: Retry automatically after transient connect failures

**Files:**
- Create: `src/raatik/retry.rs` (std-only)
- Modify: `src/raatik/mod.rs`, `src/client.rs` (`check_if_retry`)
- Test: inline tests in `retry.rs`; tests next to `check_if_retry` in `src/client.rs`

**Interfaces:**
- Produces: `pub fn is_transient_connect_failure(text: &str) -> bool` — true only when the lower-cased text starts with `failed to connect via rendezvous server`, `failed to connect via relay server`, or `failed to make direct connection to remote desktop`.

- [x] **Step 1: Write the failing tests** in `retry.rs`:

```rust
#[test] fn rendezvous_relay_and_direct_failures_are_transient() {
    assert!(is_transient_connect_failure("Failed to connect via rendezvous server: Please try later"));
    assert!(is_transient_connect_failure("Failed to connect via relay server: deadline has elapsed: Please try later"));
    assert!(is_transient_connect_failure("Failed to make direct connection to remote desktop: Please try later"));
}
#[test] fn key_and_other_failures_are_not() {
    assert!(!is_transient_connect_failure("Failed to secure tcp: bad key: Please try later"));
    assert!(!is_transient_connect_failure("WebRTC failed: x"));
    assert!(!is_transient_connect_failure("Key mismatch"));
    assert!(!is_transient_connect_failure(""));
}
```

- [x] **Step 2: See them fail, implement, see them pass** with the `rustc --test` command.
- [x] **Step 3: Add the crate tests** in `src/client.rs`:

```rust
#[test] fn transient_connect_failures_are_retried() {
    assert!(check_if_retry("error", "Connection Error", "Failed to connect via relay server: deadline has elapsed: Please try later", false));
    assert!(check_if_retry("error", "Connection Error", "Failed to connect via rendezvous server: Please try later", false));
}
#[test] fn permanent_failures_are_still_not_retried() {
    assert!(!check_if_retry("error", "Connection Error", "Failed to secure tcp: bad key: Please try later", false));
    assert!(!check_if_retry("error", "Connection Error", "Key mismatch", false));
    assert!(!check_if_retry("error", "Connection Error", "Failed to connect via relay server: Remote desktop is offline: Please try later", false));
    assert!(!check_if_retry("error", "Other", "Failed to connect via rendezvous server: Please try later", false));
}
```

- [x] **Step 4: Change `check_if_retry`.** Replace the clause `!text.to_lowercase().contains("failed")` with `(!text.to_lowercase().contains("failed") || crate::raatik::retry::is_transient_connect_failure(text))`. Every other clause stays, so "offline", "resolve", "mismatch", "handshake", "not allowed" still veto a retry.
- [x] **Step 5: Check the way out.** Read `flutter/lib/models/model.dart` (`showMsgBox`, `reconnect`) on the branch and confirm, without changing it, that the retry dialog still shows the countdown reconnect button and an OK button that closes the session, and that the wait doubles each time. Write the confirmation into the commit body.
- [x] **Step 6: Verify and commit.** `raatik-check` green. Commit: `feat: retry automatically when the rendezvous or relay connection fails`.

---

### Task 10: Test build and the owner's check list

By owner decision (2026-12-22) the executor creates no virtual machine, tests on no second machine, and does not install the build on this workstation. So this plan exercises no real remote session. Say that plainly in `acceptance.md` and in the final report; do not describe any row below as checked.

**Files:**
- Create: `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/acceptance.md`

**Interfaces:**
- Consumes: the branch after Task 9.
- Produces: the installer artifact of `raatik-windows`, and `acceptance.md` holding the build and gate results plus the check list below with every row `not-run`. The owner or a supporter runs the list later on real machines.

- [x] **Step 1: Build.** Dispatch `raatik-windows` on the branch. The icon, UAC-manifest and brand-leak gates pass. Record the run id, the artifact name and the installer SHA-256.
- [x] **Step 2: Write the check list into `acceptance.md`, in Persian and in plain words** a non-technical tester can follow: one action per row and what should be seen. Keep the ids.

| Id | Action | What should be seen |
|---|---|---|
| I1 | Run the installer on a machine without RaatikDesk | Only the install page, no "Run without install"; after installing, the home page shows the ID and password |
| G2 | Look at the home page | «نسخه 2027.0.1» next to the title, the same number as in the installer's file name; the copy button copies `2027.0.1` |
| S2 | Stop the RaatikDesk service in Windows Services, open the app | «سرویس اجرا نشده», the ID shown as «—»; «اجرای سرویس» brings the page back to ready |
| S4 | Restart Windows and open the app at once | No «سرویس اجرا نشده»; it becomes ready by itself |
| S3 | On a machine whose logged-in user is not an administrator, receive a session from another machine with the new build | The supporter can click and type in a window opened "as administrator" and in the Windows permission prompt |
| N1 | Connect to a machine for the first time | The picture starts at low quality with sound off; raising the quality from the toolbar works |
| N2 | On that same first connection (sound off), start a voice call, accept it, talk, then end it | Both sides hear each other during the call; after it the remote computer's sound is off again |
| R1 | During a session, unplug the customer's network for 20 seconds | The session comes back by itself |
| R2 | Try to connect while your own network is off | A retry message with a countdown and an OK button; OK closes it |
| R3 | Open a TCP tunnel window with your network off and connect to the local port | An error with OK only; OK returns to the tunnel list |
| G1 | While doing the rows above | The name "RustDesk" appears nowhere |

Add one technical row for whoever reads logs: after S3 the server log on the controlled machine contains `raatik input-context: system=true … service=true portable_service=false`.

- [x] **Step 3: Commit.** `docs: build results and the owner's check list for the 1.5.5 branch`.

---

### Task 11: In-app update prompt (the 2026-11-08 plan, corrected)

**Files:** as listed in `docs/superpowers/plans/2026-11-08-raatikdesk-updates.md` tasks UP-1 (W), UP-2 (A, then R), UP-3 (R), UP-4 (R), plus an edit of that plan and of `docs/superpowers/specs/2026-11-08-raatikdesk-update-contract.md`.

**Interfaces:**
- Consumes: the branch after Task 10. Nothing of UP-1…UP-4 exists yet in W, A or R.
- Produces: the update feature as that plan defines it, on branches W `feat/raatikdesk-update-catalog`, A `feat/raatikdesk-publisher`, and R's current branch.

- [x] **Step 1: Correct the old plan and contract before executing them.** Edit the two documents so they say the following, then commit (`docs: align the update plan with 1.5.5 and installed-only mode`):
  1. **No portable mode.** Remove: the «اجرای نسخهٔ جدید» action, the test `portable_launch_label`, "Implement portable distinction", `installationKind=portable` (UP-C03), `UpdateScope::Portable` and the `session.lock` gate (UP-C05), all of UP-C07, the "portable --noinstall" test in UP-C08, and the portable rows of the delivery matrix. Keep the packer change `--raatik-extract-only` and the MSI "unsupported installation" case.
  2. **Permission name.** `Permissions.UpdaterVersions.Manage` no longer exists in W; use `Permissions.Versions.Manage` (as `UpdaterVersionModule` does since the 2026-11-24 permission catalog migration).
  3. **Test location in W.** There is no `tests/AutoFiWebV3.Api.Tests/Features/`; put the tests in `tests/AutoFiWebV3.Api.Tests/RaatikDeskVersion/`, following `FormTutorials/FormTutorialApiHost.cs`.
  4. **Uploader guard in A.** `AutoFi.Acc.UpdateUploader/Program.cs` `Main` now calls `VerifyPackageSource(filePath)` first and accepts only `Update-X.Y.Z.zip` / `Updater-X.Y.Z.zip` built from clean `origin/master`. The `--product raatikdesk` branch must be taken before that guard, must not weaken it for AutoFi packages, and gets a test for both directions. Never run the real uploader to test; it uploads for real.
  5. **Upstream's updater is not reused.** At 1.5.5 `updater.rs::check_update` fetches metadata signed with upstream's key from `github.com/rustdesk`, and `main_set_common` accepts `update-me` only for an artifact verified that way. The fork keeps its own path (`src/raatik/updates.rs`, `update_gate.rs`, `update_install.rs`, FFI `raatik_update_*`). Do not call `update_to_verified`, `VERIFIED_UPDATE_ARTIFACT` or `update_me`. Keep both custom-client gates closed.
  6. **Renamed upstream symbols.** `get_download_file_from_url` → `get_update_download_file_from_url`; `update_to(file)` → `update_to_verified(file, sha256, size)`; `update_me_msi` takes `expected_sha256`; `ipc.rs` is now `src/ipc/{auth,windows,portable,…}.rs`; option keys are in `libs/base/src/config/keys.rs` (`use` paths change; no new key is needed).
  7. **IPC authorization.** `authorize_windows_main_ipc_connection` accepts a peer that is SYSTEM or in the same session and whose exe path equals the current exe. The plan's `Data::RaatikUpdateStatus` query and its elevated worker must pass this check; add a test that proves the worker can talk to the service, and stop and report if it cannot.
  8. **Version.** The first update-enabled build is `2027.0.1`; `raatik/verify_release_version.py` (created in UP-2) must find the same version in `Cargo.toml`, `libs/portable/Cargo.toml`, `flutter/pubspec.yaml` and the workflow.
  9. **Installed-only interaction.** The downloaded installer is started with arguments, so Task 6's rule does not redirect it; the update transaction must still end with the service running, or Task 7's gate will block the home page.
  10. **No native runs by the executor.** The old plan's native update cases (update while a session is active, declined elevation, truncated or tampered download, data kept after update) are not run on real or virtual machines in this plan. Automated tests with the plan's fixtures still apply; add the native cases to the owner's check list of Task 10 as `not-run`.
- [x] **Step 2: Execute UP-1, UP-2, UP-3, UP-4 in that order** exactly as the corrected plan and contract say, with their own tests and commits. W and A work happens on their own branches from clean `main` / `master`; W migrations only through `dotnet ef`. Local databases may be used freely for W tests; production stays untouched.
- [x] **Step 3: Stop before anything that publishes.** These need the owner's explicit go-ahead, one by one: deploying W (migration `AddRaatikDeskVersions` and the new endpoints), creating the Drive site `raatikdesk-updates`, publishing an installer with the uploader, merging W or A to their main branches. Prepare each and list it in the final report.

---

### Task 12: Hand-off

**Files:**
- Create: `docs/superpowers/evidence/2026-12-22-upstream-1.5.5/handoff.md`

- [x] **Step 1: Write `handoff.md`:** what was merged and built (branch heads in R, H, W, A, I; CI run ids; installer SHA-256); every acceptance row and its status; the owner gates from Task 11 Step 3; the rollout rule (sessions between an old and a new build were not tested, by owner decision; every machine, support and customer, removes the old build and installs the new one; current builds cannot check for updates, so the customer gets the first new installer from a download link the supporter gives; the customer reads the version from the home page to confirm); the date to rerun `rustdesk-relay-stats.sh` (30 days after most support machines run the new build) and the baseline to compare with (November 22%, December 36% reconnects; 54 timeouts).
- [x] **Step 2: Update shared memory** (`raatik-memory`, project slug per `list_projects`): OSS hbbs 1.1.16 does not support registration over TCP; RaatikDesk is installed-only since `2027.0.1` and why; the relay host uses BBR. No secrets, no paths.
- [x] **Step 3: Commit** `docs: hand-off for the 1.5.5 branch`. Do not merge the branch into `raatik/ui-numbers-rtl`, do not publish, do not close issues; report to the owner.
