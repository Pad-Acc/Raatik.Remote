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
5. Publish with AutoFi's uploader (branch `feat/raatikdesk-publisher` until merged), from the `AutoFi` folder:

   ```powershell
   dotnet run --project AutoFi.Acc.UpdateUploader -c Release -- D:\Release\RaatikDesk-X.Y.Z-install.exe --product raatikdesk --metadata D:\Release\RaatikDesk-X.Y.Z-release.json
   ```

6. Check `GET https://api.raatik.com/api/Updates/raatikdesk/latest` shows the new version.

## What the uploader needs

`AutoFi.Acc.UpdateUploader/.env`: `DRIVE_API_KEY`, `API_USERNAME`, `API_PASSWORD` (an account with
`Versions.Manage`). `DRIVE_BASE_URL` / `API_BASE_URL` must be the production hosts (their defaults).

Exit code: 0 published (or already published identically), 1 failed, 2 wrong command line.

## Sidecar and receipt

Sidecar: exactly `schema, appId, platform, version, releaseDate, sizeBytes, sha256, sourceCommit`.

After a verified upload the uploader writes `<sidecar>.receipt.json` (`sidecarSha256`, `metadata`),
readable only by you, SYSTEM and administrators. It holds the download URL with its token: do not share
or commit it. If registration fails, run the same command again: it registers from the receipt without
uploading. A changed sidecar or installer is refused. To correct a published release, publish a greater
version; there is no edit or delete.
