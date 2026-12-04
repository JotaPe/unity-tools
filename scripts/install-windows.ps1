# Install Unity Tools (Package Explorer + Project Cleaner) for the current Windows user
# and register .unitypackage file association + Windows Explorer context menu entries:
#   - Extract Here
#   - Extract Here (Smart Folder)
[CmdletBinding()]
param(
    [string]$ReleaseDir = $(if (Test-Path (Join-Path $PSScriptRoot "unity-package-explorer.exe")) { $PSScriptRoot } else { Join-Path (Split-Path -Parent $PSScriptRoot) "target\release" }),
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\UnityTools")
)

$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

function Install-Binary([string]$Name) {
    $src = Join-Path $ReleaseDir $Name
    if (-not (Test-Path $src)) {
        throw "Release binary not found: $src. Run 'cargo build --release --workspace' first."
    }
    $dst = Join-Path $InstallDir $Name
    Get-ChildItem -Path $InstallDir -Filter "$Name*.old" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    if (Test-Path $dst) {
        try { Remove-Item -Force $dst -ErrorAction Stop }
        catch {
            $old = "$dst.$(Get-Date -Format 'yyyyMMddHHmmss').old"
            Move-Item -Force $dst $old
        }
    }
    Copy-Item -Force $src $dst
    return $dst
}

$peExe = Install-Binary "unity-package-explorer.exe"
$pcExe = Install-Binary "unity-project-cleaner.exe"

# Start Menu shortcuts
$wsh = New-Object -ComObject WScript.Shell
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"

$sc1 = $wsh.CreateShortcut((Join-Path $startMenuDir "Unity Package Explorer.lnk"))
$sc1.TargetPath = $peExe
$sc1.WorkingDirectory = $InstallDir
$sc1.Description = "Browse, pack, and extract Unity .unitypackage archives"
$sc1.Save()

$sc2 = $wsh.CreateShortcut((Join-Path $startMenuDir "Unity Project Cleaner.lnk"))
$sc2.TargetPath = $pcExe
$sc2.WorkingDirectory = $InstallDir
$sc2.Description = "Scan Unity workspaces and safely reclaim caches, builds, and unused packages"
$sc2.Save()

# File association: .unitypackage -> UnityPackageExplorer.Package
New-Item -Path "HKCU:\Software\Classes\.unitypackage" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\.unitypackage" -Name "(Default)" -Value "UnityPackageExplorer.Package"

New-Item -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package" -Name "(Default)" -Value "Unity Package"

New-Item -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package\DefaultIcon" -Name "(Default)" -Value "`"$peExe`",0"

New-Item -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\UnityPackageExplorer.Package\shell\open\command" -Name "(Default)" -Value "`"$peExe`" `"%1`""

New-Item -Path "HKCU:\Software\Classes\Applications\unity-package-explorer.exe\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\unity-package-explorer.exe\shell\open\command" -Name "(Default)" -Value "`"$peExe`" `"%1`""

# Windows Explorer context menu entries on .unitypackage files
# Registered on both ProgID and SystemFileAssociations\.unitypackage so they always appear in Explorer.
$contextRoots = @(
    "HKCU:\Software\Classes\UnityPackageExplorer.Package\shell",
    "HKCU:\Software\Classes\SystemFileAssociations\.unitypackage\shell"
)

foreach ($root in $contextRoots) {
    $eh = Join-Path $root "UnityPackageExplorer.ExtractHere"
    New-Item -Path "$eh\command" -Force | Out-Null
    Set-ItemProperty -Path $eh -Name "(Default)" -Value "Extract Here"
    Set-ItemProperty -Path $eh -Name "Icon" -Value "`"$peExe`",0"
    Set-ItemProperty -Path "$eh\command" -Name "(Default)" -Value "`"$peExe`" --extract-here `"%1`""

    $ehs = Join-Path $root "UnityPackageExplorer.ExtractHereSmart"
    New-Item -Path "$ehs\command" -Force | Out-Null
    Set-ItemProperty -Path $ehs -Name "(Default)" -Value "Extract Here (Smart Folder)"
    Set-ItemProperty -Path $ehs -Name "Icon" -Value "`"$peExe`",0"
    Set-ItemProperty -Path "$ehs\command" -Name "(Default)" -Value "`"$peExe`" --extract-here-smart `"%1`""
}

# Notify Windows Explorer of shell association changes
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ShellNotify {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@ -ErrorAction SilentlyContinue
try { [ShellNotify]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero) } catch {}

Write-Host "Installed Unity Package Explorer -> $peExe"
Write-Host "Installed Unity Project Cleaner  -> $pcExe"
Write-Host "Registered Windows Explorer context menu: 'Extract Here' and 'Extract Here (Smart Folder)' for .unitypackage"
