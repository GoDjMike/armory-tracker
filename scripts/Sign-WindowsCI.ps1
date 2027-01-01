#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('self-signed','signpath')][string]$Provider,
    [Parameter(Mandatory)][ValidateSet('binaries','installer')][string]$Stage
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:CI_RUNNER_TYPE -ne 'github-hosted') {
    throw 'This script is for disposable GitHub-hosted Windows runners only.'
}
$tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (-not $tool) { throw 'Windows SDK SignTool not found.' }
$signTool = $tool.FullName
$release = 'src-tauri/target/release'
$output = 'artifacts/windows'
$version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
$apps = @('armory-tracker.exe', 'armory-relay.exe')
$installer = "Armory-Tracker_${version}_x64-setup.exe"

function Assert-ArmorySignature([string]$File) {
    & $signTool verify /pa /all /q $File
    if ($LASTEXITCODE -ne 0) { throw "Authenticode verification failed for $File" }
    $signature = Get-AuthenticodeSignature -LiteralPath $File
    if ($signature.Status -ne 'Valid') { throw "Invalid signature on $File" }
    $fingerprint = $signature.SignerCertificate.GetCertHashString('SHA256')
    if ($fingerprint -ne $env:EXPECTED_SIGNER_SHA256) { throw "Unexpected publisher on $File" }
    if ($Provider -eq 'signpath' -and -not $signature.TimeStamperCertificate) {
        throw "SignPath must timestamp $File"
    }
}

function Set-ArmorySignature([string]$Name, [string]$Destination) {
    if ($Provider -eq 'self-signed') {
        & $signTool sign /q /sha1 $env:TEST_CERT_THUMBPRINT /fd SHA256 $Destination
        if ($LASTEXITCODE -ne 0) { throw "Could not sign $Name" }
    } else {
        $received = "artifacts/signed-$Stage/$Name"
        Assert-ArmorySignature $received
        Copy-Item -LiteralPath $received -Destination $Destination -Force
    }
    Assert-ArmorySignature $Destination
}

if ($Stage -eq 'binaries') {
    foreach ($name in $apps) {
        Set-ArmorySignature $name "$release/$name"
    }
    # Patching the executable after signing would invalidate its signature.
    npm.cmd run tauri -- bundle --ci --bundles nsis --no-sign --no-binary-patching
    if ($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed.' }
    New-Item -ItemType Directory -Path $output | Out-Null
    Copy-Item -LiteralPath "$release/bundle/nsis/Armory Tracker_${version}_x64-setup.exe" -Destination "$output/$installer"
    return
}

Set-ArmorySignature $installer "$output/$installer"
$extracted = Join-Path $env:RUNNER_TEMP "payload-$([guid]::NewGuid())"
& 7z.exe e -y "-o$extracted" "$output/$installer" @apps
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect the signed installer.' }
foreach ($name in $apps) {
    Assert-ArmorySignature "$extracted/$name"
    if ((Get-FileHash "$extracted/$name").Hash -ne (Get-FileHash "$release/$name").Hash) {
        throw "The installer contains a different copy of $name"
    }
    Copy-Item -LiteralPath "$release/$name" -Destination "$output/$name"
}

$files = @($installer) + $apps
if ($Provider -eq 'self-signed') {
    $warning = 'TEST BUILD ONLY. Self-signed with a temporary certificate. Windows does not trust this publisher by default.'
    $warning | Set-Content -LiteralPath "$output/TEST-BUILD.txt" -Encoding ascii
    $files += 'TEST-BUILD.txt'
}
$hashes = foreach ($name in $files) {
    $hash = (Get-FileHash -LiteralPath "$output/$name" -Algorithm SHA256).Hash
    "$($hash.ToLowerInvariant())  $name"
}
$hashes | Set-Content -LiteralPath "$output/SHA256SUMS.txt" -Encoding ascii
@(
    "### Windows x64 ($Provider)"
    "Verified desktop, relay and installer for commit $env:GITHUB_SHA."
    "Signer SHA-256 **$env:EXPECTED_SIGNER_SHA256**"
    '~~~'
    $hashes
    '~~~'
) | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY
