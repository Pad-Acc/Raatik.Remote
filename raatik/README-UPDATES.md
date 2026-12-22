# Publishing a RaatikDesk update

CI builds; it never publishes. Publishing is a deliberate owner action.

## Order

1. Deploy the Web V3 API with the RaatikDesk catalog (`RaatikDeskVersions` migration). Check:
   `GET https://api.raatik.com/api/Updates/raatikdesk/latest` answers 404 `release_not_found`.
2. In RaatikDrive's dashboard, create the site `raatikdesk-updates`.
3. Pick a version greater than the published one and set it in `Cargo.toml`, `libs/portable/Cargo.toml`,
   `Cargo.lock`, `flutter/pubspec.yaml` (`X.Y.Z+buildNumber`) and the workflows.
   `python raatik/verify_release_version.py --version X.Y.Z --sources-only` must pass.
4. Run the `raatik-windows` workflow and download the artifact `raatikdesk-windows-x86_64`:
   `RaatikDesk-X.Y.Z-install.exe` and `RaatikDesk-X.Y.Z-release.json` (the sidecar). Do not modify either.
5. Take the commit of the run you chose in step 4 from GitHub, not from the sidecar
   (`gh run view <run-id> --json headSha`), and check that it is on the release branch:

   ```powershell
   git fetch raatik
   git merge-base --is-ancestor <commit> raatik/<release branch>   # exit code must be 0
   ```

6. Publish with AutoFi's uploader (branch `feat/raatikdesk-publisher` until merged), from the `AutoFi` folder:

   ```powershell
   dotnet run --project AutoFi.Acc.UpdateUploader -c Release -- D:\Release\RaatikDesk-X.Y.Z-install.exe --product raatikdesk --metadata D:\Release\RaatikDesk-X.Y.Z-release.json --confirm-commit <commit>
   ```

   It prints version, source commit, build date, size and SHA-256. It uploads only if the version is not yet
   published, then downloads the permanent link and compares it with the local file before registering.
   Registration is live at once and cannot be edited.

7. Check `GET https://api.raatik.com/api/Updates/raatikdesk/latest` shows the new version.

## What the uploader needs

`AutoFi.Acc.UpdateUploader/.env`: `DRIVE_API_KEY`, `API_USERNAME`, `API_PASSWORD` (an account with
`Versions.Manage`). `DRIVE_BASE_URL` / `API_BASE_URL` must be the production hosts (their defaults).

Exit code: 0 published (or already published with this installer), 1 failed, 2 wrong command line or
`--confirm-commit` differs from the sidecar.

## Sidecar and receipt

Sidecar: exactly `schema, appId, platform, version, releaseDate, sizeBytes, sha256, sourceCommit`.

After a verified upload the uploader writes `<sidecar>.receipt.json` (`sidecarSha256`, `metadata`),
readable only by you, SYSTEM and administrators. It holds the download URL with its token: do not share
or commit it. If registration fails, run the same command again: it registers from the receipt without
uploading. A changed sidecar or installer is refused. To correct a published release, publish a greater
version; there is no edit or delete.

If the run says the permanent link cannot be downloaded or delivers another file (for example the file was
deleted on the Drive) and the version is not registered yet, delete `<sidecar>.receipt.json` and run the same
command again: the installer is uploaded again. A failed upload does not resume; it starts from the first chunk.

After a 409, delete the receipt and run the same command again. It reports "already published" if the published
installer is this one; otherwise publish a greater version.
