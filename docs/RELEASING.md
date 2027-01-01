# Signing Armory Tracker for Windows

Build locally on a trusted Windows x64 workstation from a reviewed tag. No GitHub workflow receives a signing key. Ordinary `npm run build:windows` builds are for local testing only.

## Prepare a release

1. Install the [build prerequisites](../README.md#try-it-on-windows), PowerShell 7, Git and GitHub CLI. Start PowerShell from a Windows SDK developer shell with [SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool) on PATH.
2. Obtain a publicly trusted Windows code-signing certificate and install the provider's key middleware. This workflow uses [Tauri's Windows signing](https://v2.tauri.app/distribute/sign/windows/) with a certificate in the current user's Personal store. A hardware-backed key is fine if SignTool can use it through the Windows store. For a remote-only signing service, adapt the signing integration before release.
3. Review version numbers in both package manifests and locks and in `src-tauri/tauri.conf.json`. Run the [tests](../README.md#build-and-test). Create and push a version tag such as `v1.0.0` on the reviewed commit when ready.
4. Use a fresh, clean checkout of that tag without local environment overrides. Run `npm ci`. Find the intended certificate and obtain its RFC 3161 timestamp URL from the provider. Keep keys, PINs and certificate exports out of Git.

```powershell
Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Select-Object Subject, Thumbprint, NotAfter
$thumbprint = Read-Host 'Signing certificate thumbprint'
$timestamp = Read-Host 'Provider RFC 3161 URL'
./scripts/Build-WindowsRelease.ps1 -Thumbprint $thumbprint -TimestampUrl $timestamp
```

The script checks the local tag, builds in a fresh target directory and verifies the publisher, timestamp and Authenticode status of the desktop, relay and NSIS installer. It stages only verified files and SHA-256 checksums under `artifacts/v<version>/`. It never uploads files. The application signature does not issue an HTTPS certificate for mobile sessions.

## Draft and review

Test the staged installer on clean Windows 10 and 11 systems. Check first launch, upgrades with a copy of test data, QR pairing, permissions, barcode capture, queue sync and uninstall. Confirm the installed desktop and relay signatures. Keep private databases and screenshots out of the release.

From the same tagged checkout, use the [GitHub CLI draft option](https://cli.github.com/manual/gh_release_create) after verifying the remote tag points to the same commit.

```powershell
$version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
$tag = "v$version"
$folder = "artifacts/$tag"
gh release create $tag --repo GoDjMike/armory-tracker --verify-tag --draft --generate-notes "$folder/Armory-Tracker_${version}_x64-setup.exe" "$folder/armory-tracker.exe" "$folder/armory-relay.exe" "$folder/SHA256SUMS.txt"
```

Review the draft and downloads before publishing. Identify the setup executable as the normal download, the desktop executable as requiring WebView2 and the relay as optional for administrators. Document any database migration and backup steps.
