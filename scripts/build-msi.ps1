# Build Windows MSI installer for Unity Tools (Package Explorer + Project Cleaner) using WiX Toolset v5.
#
# Usage:
#   .\scripts\build-msi.ps1 [-Build] [-Version 0.1.0] [-ReleaseDir target\release] [-OutDir dist]
[CmdletBinding()]
param(
    [switch]$Build,
    [string]$Version = "",
    [string]$ReleaseDir = "",
    [string]$OutDir = "",
    [ValidateSet("x64", "arm64")]
    [string]$Arch = "x64"
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($ReleaseDir)) {
    $ReleaseDir = Join-Path $RepoRoot "target\release"
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $RepoRoot "dist"
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoToml = Join-Path $RepoRoot "crates\package-explorer\Cargo.toml"
    $match = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if ($match) {
        $Version = $match.Matches[0].Groups[1].Value
    } else {
        $Version = "0.1.0"
    }
}

# Strip any leading 'v' or prerelease suffix for MSI ProductVersion (major.minor.patch)
$MsiVersion = ($Version -replace '^v', '' -replace '-.*$', '')

if ($Build) {
    Write-Host "==> Building release binaries..."
    Push-Location $RepoRoot
    try {
        cargo build --release --workspace
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$peExe = Join-Path $ReleaseDir "unity-package-explorer.exe"
$pcExe = Join-Path $ReleaseDir "unity-project-cleaner.exe"
foreach ($bin in @($peExe, $pcExe)) {
    if (-not (Test-Path $bin)) {
        throw "Release binary not found: $bin. Pass -Build or run 'cargo build --release --workspace' first."
    }
}

# Locate or install WiX v5 CLI
$dotnetTools = Join-Path $env:USERPROFILE ".dotnet\tools"
if (Test-Path $dotnetTools) {
    $env:PATH = "$dotnetTools;$env:PATH"
}

$wixCmd = Get-Command wix -ErrorAction SilentlyContinue
if (-not $wixCmd) {
    $dotnetCmd = Get-Command dotnet -ErrorAction SilentlyContinue
    if (-not $dotnetCmd) {
        throw "WiX CLI ('wix') not found and 'dotnet' is not installed. Install .NET SDK or WiX Toolset v5."
    }
    Write-Host "==> Installing WiX Toolset v5 global tool..."
    dotnet tool install --global wix --version 5.*
    if ($LASTEXITCODE -ne 0) { throw "Failed to install wix global tool" }
    $env:PATH = "$dotnetTools;$env:PATH"
    $wixCmd = Get-Command wix -ErrorAction Stop
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$archLabel = if ($Arch -eq "x64") { "x86_64" } else { $Arch }
$msiPath = Join-Path $OutDir "unity-tools-$MsiVersion-$archLabel.msi"
$wxsPath = Join-Path $RepoRoot "packaging\windows\unity-tools.wxs"

Write-Host "==> Building MSI installer: $msiPath (version $MsiVersion, arch $Arch)..."
& $wixCmd.Source build $wxsPath `
    -arch $Arch `
    -d "ProductVersion=$MsiVersion" `
    -d "ReleaseDir=$ReleaseDir" `
    -d "RepoRoot=$RepoRoot" `
    -o $msiPath

if ($LASTEXITCODE -ne 0) {
    throw "wix build failed with exit code $LASTEXITCODE"
}

$item = Get-Item $msiPath
Write-Host ("==> Built {0} ({1:N2} MB)" -f $item.FullName, ($item.Length / 1MB))
