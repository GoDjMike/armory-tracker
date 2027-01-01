# Signing Armory Tracker for Windows

Use [Sign Windows build](https://github.com/GoDjMike/armory-tracker/actions/workflows/windows-signing.yml) for manual Windows x64 builds from `main`. The workflow has read-only repository permissions and never creates a GitHub Release. Local `npm run build:windows` builds remain unsigned by default.

## Self-signed test build

1. In **Actions → Sign Windows build**, choose **Run workflow** on `main`. Leave **Signing provider** set to `self-signed`.
2. Leave **Keep downloadable Actions artifacts** unchecked for a verification run. Check it only if the binaries can be shared publicly. The verified download stays on the run page for seven days.
3. Review the run summary for the commit, signer fingerprint and SHA-256 checksums. If retained, download the `armory-tracker-x64-self-signed` artifact and extract it. Compare `Get-FileHash .\*.exe -Algorithm SHA256` with the **run summary** before testing.

Each run generates a different non-exportable key and a 30-day test certificate. Only the disposable GitHub-hosted Windows runner trusts it. The key is discarded with the runner. The signatures have no timestamp. Expect Windows trust warnings on other computers. Never ask customers to install the test certificate or disable Windows security. [Microsoft's signing guidance](https://learn.microsoft.com/en-ie/windows/apps/package-and-deploy/code-signing-options) covers this limitation.

## Switch to SignPath

After [SignPath approval](https://signpath.org/terms), configure the [GitHub integration](https://docs.signpath.io/trusted-build-systems/github) for this repository. No workflow edit is required.

1. Create two [ZIP artifact configurations](https://docs.signpath.io/artifact-configuration/syntax) in the project using the exact slugs [windows-binaries](../deploy/signpath/windows-binaries.xml) and [windows-installer](../deploy/signpath/windows-installer.xml). Use a signing policy that allows these configurations, requires review of the source commit and produces timestamped Windows signatures.
2. In **Settings → Environments**, protect the `signpath` environment. Restrict deployments to `main`, require a reviewer and restrict changes to workflow and signing files. Use an environment secret for the submitter token. Keep it out of repository-wide secrets and the `windows-test` environment.
3. Configure these values in the `signpath` environment.

| Type | Name | Value |
| --- | --- | --- |
| Secret | `SIGNPATH_API_TOKEN` | Submitter token limited to the project's signing policy |
| Variable | `SIGNPATH_ORGANIZATION_ID` | Organization ID |
| Variable | `SIGNPATH_PROJECT_SLUG` | Project slug |
| Variable | `SIGNPATH_POLICY_SLUG` | Signing policy slug |
| Variable | `SIGNPATH_CERT_SHA256` | Expected signing certificate SHA-256 fingerprint, 64 hex digits without separators |

Confirm the public certificate with the provider before pinning it. For a DER-encoded public certificate, use `(Get-FileHash .\publisher.cer -Algorithm SHA256).Hash`. Update the fingerprint when the provider rotates the certificate.

Choose `signpath` on the run form and enable artifact retention. SignPath requires uploading two intermediate ZIPs to GitHub Actions. These are visible on the public repository for one day. Review both signing requests, first for the desktop and relay, then for the installer. Only use the final `armory-tracker-x64-signpath` artifact. Missing provider settings, untrusted signatures, a different signer or missing timestamps stop the run.

Both providers sign the desktop and relay before NSIS packaging. The workflow signs the installer, extracts its payload and verifies both embedded signatures and file hashes against the standalone binaries. The generated NSIS uninstaller is outside this signing workflow. Code signing does not supply HTTPS for mobile sessions.

## Local release with a trusted certificate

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

## Publish a test preview

When explicitly releasing a self-signed preview, use a separate prerelease tag on the verified run's exact commit. Upload only the verified installer and its SHA-256 checksum. Mark the release as a **prerelease**, label the test signature in the title and file name, and include the run link, certificate expiration, known issues and Windows trust limitations. Never distribute the test certificate as a trust root. Use a publicly trusted signer for stable releases.

## Draft and review a publicly trusted release

For a SignPath build, tag the exact reviewed commit shown in the successful run. Check out that tag, extract the final verified files into `artifacts/v<version>/` and compare their hashes to the run summary. For a local build, use the files staged by the script above.

Test the staged installer on clean Windows 10 and 11 systems. Check first launch, upgrades with a copy of test data, QR pairing, permissions, barcode capture, queue sync and uninstall. Confirm the installed desktop and relay signatures. Keep private databases and screenshots out of the release.

From the same tagged checkout, use the [GitHub CLI draft option](https://cli.github.com/manual/gh_release_create) after verifying the remote tag points to the same commit.

```powershell
$version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
$tag = "v$version"
$folder = "artifacts/$tag"
gh release create $tag --repo GoDjMike/armory-tracker --verify-tag --draft --generate-notes "$folder/Armory-Tracker_${version}_x64-setup.exe" "$folder/armory-tracker.exe" "$folder/armory-relay.exe" "$folder/SHA256SUMS.txt"
```

Review the draft and downloads before publishing. Identify the setup executable as the normal download, the desktop executable as requiring WebView2 and the relay as optional for administrators. Document any database migration and backup steps.
