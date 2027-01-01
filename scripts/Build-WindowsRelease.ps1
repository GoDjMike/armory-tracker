#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{40}$')]
    [string]$Thumbprint,

    [Parameter(Mandatory)]
    [ValidatePattern('^https?://[^ ]+$')]
    [string]$TimestampUrl
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $IsWindows) { throw 'Windows is required for Authenticode signing.' }

$certificate = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
    Where-Object { $_.Thumbprint -eq $Thumbprint -and $_.HasPrivateKey }
if (-not $certificate -or -not $certificate.Verify()) {
    throw 'A trusted, current code-signing certificate with an accessible private key is required in CurrentUser\My.'
}

$signTool = Get-Command signtool.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $signTool) { throw 'Run from a Windows SDK developer shell with SignTool on PATH.' }

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $changes = git status --porcelain
    if ($LASTEXITCODE -ne 0 -or $changes) { throw 'Build from a clean version-controlled checkout.' }
    $version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
    $head = git rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Cannot identify the source commit.' }
    $tagCommit = git rev-parse --verify "refs/tags/v$version^{commit}"
    if ($LASTEXITCODE -ne 0 -or $tagCommit -ne $head) { throw "Check out the reviewed v$version tag first." }

    $destination = Join-Path $PWD "artifacts/v$version"
    if (Test-Path -LiteralPath $destination) { throw "Output directory already exists at $destination." }
    $work = New-Item -ItemType Directory -Path "artifacts/build-$([guid]::NewGuid())"
    $config = Join-Path $work.FullName 'signing.local.json'
    @{ bundle = @{ windows = @{
        certificateThumbprint = $Thumbprint
        digestAlgorithm = 'sha256'
        timestampUrl = $TimestampUrl
        tsp = $true
    } } } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $config -Encoding utf8NoBOM

    $previousTarget = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = Join-Path $work.FullName 'target'
        npm.cmd run build:windows -- --config $config
        if ($LASTEXITCODE -ne 0) { throw 'Tauri build or signing failed.' }
        $release = Join-Path $env:CARGO_TARGET_DIR 'release'
        $files = @(
            (Join-Path $release 'armory-tracker.exe')
            (Join-Path $release 'armory-relay.exe')
            (Join-Path $release "bundle/nsis/Armory Tracker_$($version)_x64-setup.exe")
        )
        foreach ($file in $files) {
            & $signTool verify /pa /all /v $file
            if ($LASTEXITCODE -ne 0) { throw "SignTool verification failed for $file" }
            $signature = Get-AuthenticodeSignature -LiteralPath $file
            if ($signature.Status -ne 'Valid' -or -not $signature.TimeStamperCertificate -or
                $signature.SignerCertificate.Thumbprint -ne $Thumbprint) {
                throw "Expected a valid, timestamped signature from the selected publisher on $file."
            }
        }
        $stage = New-Item -ItemType Directory -Path (Join-Path $work.FullName 'verified')
        $checksums = foreach ($file in $files) {
            $name = (Split-Path -Leaf $file).Replace(' ', '-')
            $copy = Copy-Item -LiteralPath $file -Destination (Join-Path $stage.FullName $name) -PassThru
            $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
            if ((Get-FileHash -LiteralPath $copy.FullName -Algorithm SHA256).Hash -ne $hash) { throw 'Copy verification failed.' }
            "$($hash.ToLowerInvariant())  $name"
        }
        $checksums | Set-Content -LiteralPath (Join-Path $stage.FullName 'SHA256SUMS.txt') -Encoding ascii
        [System.IO.Directory]::Move($stage.FullName, $destination)
        Write-Host "Verified release files are ready in $destination. Nothing was uploaded."
    } finally {
        $env:CARGO_TARGET_DIR = $previousTarget
    }
} finally {
    Pop-Location
}
