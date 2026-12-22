# RaatikDesk 1.5.5 upstream branch: hand-off

Date: 2026-12-22. Evidence: `acceptance.md` in this folder.

**Update, 2026-12-22 evening (owner approved):** steps 1, 2, 3, 5, 6 and 8 of section 4 are done. All branches are merged (R into `raatik/ui-numbers-rtl`, W into `main`, A into `master`, I into `main`) and pushed. Web V3 `0cc4a22` is live. Published: 2027.0.1 (`3323b55c2`, run `51047340006`) for the support and test team, and 2027.0.2 (`aa2285f5d`, run `51068325272`, same code, SHA-256 `835365e26ba09503ba731718b40e9f8ed97b698d14c04406f5b442b65263bb6e`) for rows U1 to U15. Still open: the owner's checks (steps 4 and 7) and giving a build to customers (step 9). Every acceptance row is still `not-run`. The rest of this document describes the state before these steps.

**Summary (before these steps):** nothing is merged or published, and no application is deployed. Two branches are pushed (section 1). The only production change is the TCP setting on the relay host (section 8), which is applied and active. No real session, installation or update has been run on any machine. The in-app updater exists only as code and automated tests. Every acceptance row is `not-run`.

## 1. Repository state

| Repo | Location | Branch | Head | Pushed | Merged |
|---|---|---|---|---|---|
| R (RaatikDesk) | `RaatikRemote/rustdesk` | `raatik/2026.12-upstream-1.5.5` | `3323b55c2` | yes, to remote `raatik` | nowhere |
| H (hbb_common) | `libs/hbb_common` in R | `raatik/1.5.5` | `25490aeb3` | yes, to remote `raatik` | nowhere |
| W (AutoFiWebV3) | `1_Main/AutoFi.Web.V3/AutoFiWebV3` | `feat/raatikdesk-update-catalog` | `c73247c` | no, local only | nowhere |
| A (AutoFi) | `1_Main/AutoFi` | `feat/raatikdesk-publisher` | `3fcd72bb2` | no, local only | nowhere |
| I (RaatikInfrastructure) | `RaatikInfrastructure` | `ops/rustdesk-net-tuning` | `ff57aeb` | no, local only | nowhere |

Notes:
- Push only to remote `raatik`. Never push to `origin` (upstream rustdesk).
- R's release line is `raatik/ui-numbers-rtl`. The branch is not merged into it.
- I's working tree has an unrelated uncommitted change (`mem0/temp-caura-soruce/caura`). Do not commit it with this work.

## 2. Builds and test results

| Check | Where | Result | Notes |
|---|---|---|---|
| `raatik-windows` run `51047340006` | GitHub CI, commit `3323b55c2` | success | Artifact `raatikdesk-windows-x86_64` (expires 2027-03-22). Installer `RaatikDesk-2027.0.1-install.exe`, SHA-256 `1c97f6ef4dd90ed0c43a9187d153d85d09e24b7aaf2b386bebae54eb02988257`. Gates listed in `acceptance.md` section 1. |
| `raatik-check` run `51041649754` | GitHub CI, commit `3323b55c2` | success | hbb_common 113 passed; RaatikDesk widget tests 87 passed (Flutter 3.22.3); root crate 448 passed. |
| W filtered tests | local, not in CI | 73 of 73 passed | Filter `RaatikDeskVersion`; PostgreSQL 15 through Testcontainers. |
| A uploader tests | local, not in CI | 100 of 100 passed | `AutoFi.Acc.UpdateUploader` test project. |

The uploader was never run against the real Drive or API. The W endpoints were never called over HTTP on a real host.

## 3. Acceptance rows

All rows are `not-run` (`acceptance.md` section 3, including its "In-app update" group). 27 rows:

| Group | Row ids |
|---|---|
| Owner and supporter checks | I1, G2, S2, S4, S3, N1, N2, R1, R2, R3, G1 |
| Technical staff | T1 |
| In-app update | U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15 |

U10 and U11 need deliberately broken test builds, which do not exist yet.

## 4. Actions that need the owner's explicit approval

Do these one at a time, in this order. Each row states what it depends on.

| # | Action | Depends on | Notes |
|---|---|---|---|
| 1 | Merge W and deploy it, with migration `AddRaatikDeskVersions` (additive, one new table). | Nothing. | Needed before any publish (the uploader registers there) and before any U row. Endpoints: `POST /api/raatikdesk-versions`, `GET /api/Updates/raatikdesk/latest`, `GET /api/Updates/raatikdesk/versions/{version}`. Check who holds `Versions.Manage` first. |
| 2 | Create the Drive site `raatikdesk-updates`. | Nothing. | Needed by step 6. |
| 3 | Merge A (`feat/raatikdesk-publisher`). | Nothing. | Until merged, the README runs the uploader from the branch. Needed by step 6. |
| 4 | Owner runs the non-update checks on a test computer with the installer from run `51047340006`. | The installer only. | Rows I1, G2, S2, S4, S3, N1, N2, R1, R2, R3, G1, T1. Does not publish anything. |
| 5 | Merge R into the release line. | Step 4 accepted by the owner. | The publishing README requires the commit to be on the release branch. |
| 6 | Publish a version with the uploader. | Steps 1, 2, 3 and 5; a build with a higher number than the one installed on the test computer. | There is no staged rollout: `latest` is one public endpoint, so every installed build that has the updater sees every published version. Do this and step 7 **before any customer has such a build**; then only test computers see it. A published number can be withdrawn only by SQL (section 7). |
| 7 | Owner runs the update rows U1 to U15 on a test computer. | Step 6. | U10 and U11 also need broken test builds, which do not exist. Never publish a broken build once customers have the updater. |
| 8 | Push or merge I (`ops/rustdesk-net-tuning`). | Live BBR check (section 8) on a relayed session. | Not authorized without approval. |
| 9 | Give a build to customers. | Steps 4 and 7 passed; step 1 done. | Follow the rollout rule (section 5). Never give out `50936349755` or `50981901692`. |

Order note: the update rows (step 7) need a higher published version, so they come after publishing.

## 5. Rollout rule

- Sessions between an old build and a new build were not tested. This is owner decision, 2026-12-22. Do not spend time on old-to-new or new-to-old sessions.
- Every machine (support and customer) removes the old build and installs the new one. Do not install over an old build.
- Current builds cannot check for updates. The first new installer reaches the customer from a download link the supporter gives.
- The customer reads the version on the home page to confirm it matches the installer name (2027.0.1).

## 6. Publishing

Use `raatik/README-UPDATES.md` in R. Do not copy secrets, tokens, `.env` contents or connection strings into tickets, chat or this document.

The README covers `--confirm-commit`, the branch check and the receipt. The uploader refuses a run without `--confirm-commit`.

## 7. Withdrawing a wrong version

Normal correction: publish a greater version. `latest` is the numeric maximum of major.minor.patch, so a wrong, too-high number hides every correct release until its row is removed. Only SQL can remove it. Get the owner's approval and take a backup first.

Table: `"RaatikDeskVersions"` (PostgreSQL, Web V3 database). Unique index on (`"Platform"`, `"Version"`).

```sql
-- 0. Backup of the table (owner approval required first).
--    pg_dump --table="RaatikDeskVersions" ...   (use the production connection, not in this document)

-- 1. Look at the row.
SELECT *
FROM "RaatikDeskVersions"
WHERE "Platform" = 'windows-x86_64'
  AND "Version" = '<wrong-version>';

-- 2. Delete exactly that row, in a transaction that checks the count.
BEGIN;
DO $$
DECLARE
  n integer;
BEGIN
  DELETE FROM "RaatikDeskVersions"
  WHERE "Platform" = 'windows-x86_64'
    AND "Version" = '<wrong-version>';
  GET DIAGNOSTICS n = ROW_COUNT;
  IF n <> 1 THEN
    RAISE EXCEPTION 'expected 1 row, deleted %', n;
  END IF;
END $$;
-- If the DO block raised an error, run ROLLBACK. Otherwise run COMMIT.
```

Clients that already installed the wrong version do not go back. This SQL does not touch the Drive file.

## 8. Production host (relay, `/opt/rustdesk`)

Kernel TCP change for the relay host. Old values: `cubic` and `1`. New values: `bbr` and `0`.

| File | Setting |
|---|---|
| `/etc/sysctl.d/90-raatik-net.conf` | `net.ipv4.tcp_congestion_control = bbr`, `net.ipv4.tcp_slow_start_after_idle = 0` |
| `/etc/modules-load.d/raatik-bbr.conf` | loads `tcp_bbr` |

Rollback, exactly:

```sh
sudo rm /etc/sysctl.d/90-raatik-net.conf /etc/modules-load.d/raatik-bbr.conf && sudo sysctl -w net.ipv4.tcp_congestion_control=cubic net.ipv4.tcp_slow_start_after_idle=1
```

Pending check, during a live relayed session:

```sh
ss -tin 'sport = :21117' | grep -c bbr
```

This check is not done yet. A non-zero count is the expected sign that BBR is in use on the relay sockets (inferred from the command; the sources do not state a threshold).

## 9. Relay statistics

Script: `scripts/rustdesk-relay-stats.sh` in I.

- **When to rerun:** 30 days after most support machines run the new build. No date is set in the sources.
- **Baseline to compare with** (hbbr logs, measured 2026-12-21):

| Period | Sessions | Lasting 60 s or more | Reconnects within 3 min (same address pair) | Shorter than 15 s | Closed with network error |
|---|---|---|---|---|---|
| 2026-11 | 767 | 516 | 115 (22%) | 184 | 46 |
| 2026-12 (to the 21st) | 785 | 469 | 169 (36%) | 242 | 66 (54 `Timeout`) |

The reconnect percentage is an upper bound: it also counts reconnects the supporter made on purpose.

## 10. Known limits and open items

**Known limits** (`acceptance.md` section 4):
- (a) If the customer's internet is down for more than about 30 seconds, the supporter must reconnect by hand.
- (b) If the RaatikDesk window is already open, running the installer (any file name) opens the install page in a separate window and the old window stays open. Not checked on a real computer.
- (c) On a shared or Remote Desktop server, the second Windows user may see the "retry" button after 60 seconds. Confirming it reinstalls the service and ends the other user's session.
- (d) During a voice call, "mute" stays ticked while audio is on.
- (e) In history, a TCP tunnel between two devices with the new version is one record, not one per forwarded connection.

**Owner information** (`final-R-review.md`):
- m13: one start check per program run. A window left open for weeks does not check again.
- m14: during a reconnect countdown and for an idle tunnel listener, no lease is held, so an update the user clicks closes those windows.
- M6: `stop-service=Y` survives an install; the run-service button clears it.
- T8/9 M4: peers with stored values keep them. Only a peer file without `disable_audio` becomes muted.
- `SystemMachine` as a whole has never run: service stop and start, registry values, starting the window for the user through Secondary Logon. The reviewer asked that the owner know this before any release.

**Open, from `final-R-review.md` re-review:**
- R1 (minor): `docs/superpowers/plans/2026-11-08-raatikdesk-examples/update-fixtures.json` still has `downloadUrl` in the example states. The test removes it before comparing. Contract says the state has none.
- R2 (minor, not caused by this change): after 24 hours, if the start check fails (for example offline), a new program goes from Idle to Error and does not show the stored version.

**Left as is** (`final-R-review.md` section 6 and section 4):
- T4 `EdgeInsets.only(left)` (cosmetic, upstream code).
- M3: the 12-second wait includes UAC.
- M5: a refused `--server` every 300 ms, only without a winlogon token.
- M7: obsolete.
- M8: About shows the ID while gated.
- M10: no widget test for page wiring.
- T8/9 M3: file transfer and terminal keep the delay (capped at 32 s).
- Retry in the relay hint of tunnel windows (existed before).
- Mute ticked during a call (known limit d).
- No wrong-certificate test (row U15).
- m15: after a rollback the home page shows the message without a button; retry is in About.
- m16: the packer tests are not in `raatik-check`.

**Test caveats:**
- The widget tests run in CI on Flutter 3.22.3, while the release build uses 3.24.5. Whether they pass on 3.24.5 is not known.
- The m4 fix (peer folder in two login tests) is proven by reading and one green CI run. The intermittent failure may not be fully gone.

**W (`final-W-review.md`):**
- I1 is closed: production AntiDos answers 429 to User-Agents containing words such as `update`, `download` or `httpclient`, so the client sends exactly `RaatikDesk/<X.Y.Z>`, pinned by a test in R. Keep it that way.
- M1: a non-unique INSERT failure logs parameters, including the full `downloadUrl` token. Redact `token=` in `EfExceptionsInterceptor`, or the owner accepts it.
- M2: no `Cache-Control` on the public GETs. Send `no-store`.
- M4: repository conventions (error codes are literals; a synchronous INSERT ignores `ct`; a test comment is wrong).
- M3 (mistaken high version cannot be withdrawn through the API): see section 7. Check who holds `Versions.Manage`.

**A (`final-A-review.md`):**
- M6: the AutoFi upload after the guard has no test (`RaatikDeskPublishTests.cs` stops at `LoadConfig`).
- The branch-ancestry check (`git merge-base --is-ancestor`) is a README step, not enforced by the uploader.
