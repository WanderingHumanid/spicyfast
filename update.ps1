<#
.SYNOPSIS
  Rebuild this checkout and install it for the current Windows user.

  The Windows counterpart of update.sh. Builds the release binary, installs
  it atomically under %LOCALAPPDATA%\Programs\Spotifast (the same folder
  the shipped installer uses), and (re)creates the per-user Start menu
  shortcut, which is what makes Windows Search find "Spotifast" when you
  start typing in Start. A running installed copy keeps working from the
  old file until it exits; restart Spotifast to use the new build.

.EXAMPLE
  .\update.ps1
  Build and install. MilkDrop is included only when its build tools are
  present (CMake, a C++ compiler, libclang, vcpkg's static GLEW); see
  -WithMilkDrop. Without them the build takes the fast path and leaves
  MilkDrop out, saying so.

.EXAMPLE
  .\update.ps1 -WithMilkDrop
  Build with MilkDrop, failing early with instructions if a tool is missing.

.EXAMPLE
  .\update.ps1 -RegisterOnly
  Skip the build: reinstall the shortcut (and scheme registration) for the
  copy already in target\release or already installed, so Start search
  picks the app up again without waiting for a compile.

.EXAMPLE
  .\update.ps1 -InstallMissing -WithMilkDrop
  Install Rust (and, for MilkDrop, CMake and the Visual Studio C++ build
  tools) with winget first when they are missing.
#>
[CmdletBinding()]
param(
  # Install under this folder instead of %LOCALAPPDATA%\Programs\Spotifast.
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Spotifast'),

  # Build with MilkDrop (libprojectM). Without this switch MilkDrop is
  # included only when every one of its build tools is already present.
  [switch]$WithMilkDrop,

  # Never build MilkDrop, even when its tools are present.
  [switch]$WithoutMilkDrop,

  # Install missing build tools with winget instead of only naming them.
  [switch]$InstallMissing,

  # Also create a desktop shortcut (the shipped installer leaves this off).
  [switch]$DesktopShortcut,

  # Register the spotify: link scheme for this user, like the installer
  # does. Off by default so a from-source build does not take links from
  # the official Spotify app unless asked.
  [switch]$RegisterSpotifyScheme,

  # Reuse the binary that is already built; only install and register it.
  [switch]$RegisterOnly,

  # Start the installed copy when the script finishes.
  [switch]$Launch,

  # Start menu folder to register the shortcut in. Defaults to the
  # per-user Programs folder Windows Search scans.
  [string]$ProgramsDir = [Environment]::GetFolderPath('Programs')
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = $PSScriptRoot
if (-not $root) { $root = (Get-Location).Path }
$exeName = 'spotifast.exe'
$installedExe = Join-Path $InstallDir $exeName
# An inherited CARGO_TARGET_DIR wins over the checkout's own target folder.
if ($env:CARGO_TARGET_DIR) {
  $builtExe = Join-Path $env:CARGO_TARGET_DIR "release\$exeName"
} else {
  $builtExe = Join-Path $root "target\release\$exeName"
}
$iconSource = Join-Path $root 'packaging\windows\spotifast.ico'

function Write-Step([string]$Message) { Write-Host "==> $Message" }
function Write-Note([string]$Message) { Write-Host "    $Message" }

# --- Tool discovery -------------------------------------------------------
# A cargo installed by rustup is not always on a shell's PATH yet (new
# terminal state), so look in the usual per-user spots before giving up.
function Refresh-Path {
  # Re-read the machine and user PATHs: a tool winget just installed has
  # updated them, but this already-running shell would never see that.
  $merged = @($env:PATH -split ';')
  foreach ($scope in @('Machine', 'User')) {
    $merged += ([Environment]::GetEnvironmentVariable('PATH', $scope) -split ';')
  }
  foreach ($candidate in @(
      (Join-Path $HOME '.cargo\bin'),
      (Join-Path $HOME 'scoop\shims'),
      'C:\ProgramData\chocolatey\bin')) {
    $merged += $candidate
  }
  $env:PATH = ($merged | Where-Object { $_ } | Select-Object -Unique) -join ';'
}

function Find-Tool([string]$Name) {
  $command = Get-Command $Name -ErrorAction SilentlyContinue
  if ($command) { return $command.Source }
  return $null
}

function Test-VsCppTools {
  # The MSVC linker is needed for any Windows build, so a missing C++
  # workload fails every feature set, not just MilkDrop.
  if (Find-Tool 'cl.exe') { return $true }
  $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
  if (Test-Path $vswhere) {
    $found = & $vswhere -latest -products * `
      -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
    if ($found) { return $true }
  }
  return $false
}

function Get-VcpkgTriplet {
  # Mirror build.rs: the triplet follows the architecture and whether the
  # static CRT is used (.cargo/config.toml turns crt-static on). Under
  # emulation PROCESSOR_ARCHITECTURE reports the emulated process, so the
  # WoW64 variable, when present, is the machine's real architecture.
  $machineArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  $arch = switch ($machineArch) {
    'ARM64' { 'arm64' }
    default { 'x64' }
  }
  return "$arch-windows-static"
}

function Test-Vs2022 {
  # projectm-sys defaults to the Visual Studio 2022 CMake generator;
  # Ninja (what CI uses) is the other supported way to configure it.
  $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
  if (-not (Test-Path $vswhere)) { return $false }
  $found = & $vswhere -version '[17.0,18.0)' -products * -property installationPath 2>$null
  return [bool]$found
}

function Test-MilkDropTools {
  # Returns the list of missing MilkDrop build tools (empty when ready).
  $missing = @()
  if (-not (Find-Tool 'cmake.exe')) { $missing += 'CMake' }
  if (-not (Find-Tool 'ninja.exe') -and -not (Test-Vs2022)) {
    $missing += 'Ninja or Visual Studio 2022 (to configure libprojectM)'
  }
  if (-not (Find-Tool 'llvm-config.exe') -and -not $env:LIBCLANG_PATH) {
    $missing += 'libclang (LLVM)'
  } elseif ($env:LIBCLANG_PATH -and -not (Test-Path $env:LIBCLANG_PATH)) {
    $missing += "libclang (LIBCLANG_PATH '$env:LIBCLANG_PATH' does not exist)"
  }
  if (-not $env:VCPKG_INSTALLATION_ROOT) {
    $missing += 'vcpkg (VCPKG_INSTALLATION_ROOT is not set)'
  } else {
    $lib = Join-Path $env:VCPKG_INSTALLATION_ROOT "installed\$(Get-VcpkgTriplet)\lib"
    $glew = Get-ChildItem $lib -Filter '*.lib' -ErrorAction SilentlyContinue |
      Where-Object { $_.BaseName -in @('glew32s', 'libglew32', 'glew32') }
    if (-not $glew) { $missing += "vcpkg GLEW static library in $lib" }
  }
  return $missing
}

function Install-WithWinget([string]$Id, [string]$ExtraArgs = '') {
  Write-Step "Installing $Id with winget..."
  $arguments = @('install', '--id', $Id, '-e', '--silent',
    '--accept-package-agreements', '--accept-source-agreements')
  if ($ExtraArgs) { $arguments += '--override', $ExtraArgs }
  # winget is the one tool this script cannot bootstrap itself.
  & winget @arguments
  if ($LASTEXITCODE -ne 0) { throw "winget could not install $Id (exit $LASTEXITCODE)." }
  Refresh-Path
}

# --- Prerequisites --------------------------------------------------------
# -RegisterOnly reuses an existing binary, so it needs none of the build
# tools; registering the shortcut (the search sync) must work on a
# machine that only ever ran the installer.
Refresh-Path

if (-not $RegisterOnly -and -not (Find-Tool 'git.exe')) {
  # The fastframe and patch dependencies are git checkouts; cargo shells
  # out to git for them, which fails obscurely over the network later.
  if ($InstallMissing) { Install-WithWinget 'Git.Git' }
  if (-not (Find-Tool 'git.exe')) {
    throw @"
git was not found. Cargo needs it to fetch this project's dependencies:
  winget install Git.Git
or run this script again with -InstallMissing.
"@
  }
}

if (-not $RegisterOnly -and -not (Find-Tool 'cargo.exe')) {
  if ($InstallMissing) {
    Install-WithWinget 'Rustlang.Rustup'
  }
  if (-not (Find-Tool 'cargo.exe')) {
    throw @"
cargo was not found. Install Rust, then run this script again:
  winget install Rustlang.Rustup
or download rustup-init.exe from https://rustup.rs and run it.
With -InstallMissing this script would have installed it for you.
"@
  }
}

if (-not $RegisterOnly -and -not (Test-VsCppTools)) {
  if ($InstallMissing) {
    Install-WithWinget 'Microsoft.VisualStudio.2022.BuildTools' `
      '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
  }
  if (-not (Test-VsCppTools)) {
    throw @"
No Visual Studio C++ build tools were found. Every Windows build needs
the MSVC linker, so cargo would only fail later and less clearly:
  winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
or run this script again with -InstallMissing.
"@
  }
}

# mise users build through mise/mbx, like update.sh does on Linux.
$miseExe = Find-Tool 'mise.exe'
$cargoExe = Find-Tool 'cargo.exe'

# --- Feature choice -------------------------------------------------------
# MilkDrop's libprojectM build (CMake + libclang + vcpkg GLEW) is the long
# and fragile part of a Windows from-source build. Default to it only when
# its tools are already here; -WithMilkDrop forces it with an early,
# specific failure, -WithoutMilkDrop never builds it.
$buildMilkDrop = $false
if ($WithMilkDrop -and $WithoutMilkDrop) {
  throw 'Pass only one of -WithMilkDrop and -WithoutMilkDrop.'
}
if (-not $RegisterOnly) {
  if ($WithMilkDrop) {
    if ($InstallMissing) {
      if (-not (Find-Tool 'cmake.exe')) { Install-WithWinget 'Kitware.CMake' }
      if (-not (Find-Tool 'ninja.exe') -and -not (Test-Vs2022)) {
        Install-WithWinget 'Ninja-build.Ninja'
      }
      if (-not (Find-Tool 'llvm-config.exe') -and -not $env:LIBCLANG_PATH) {
        Install-WithWinget 'LLVM.LLVM'
      }
    }
    $missing = Test-MilkDropTools
    if ($missing) {
      throw (@"
MilkDrop was requested but its build tools are missing:
  - $($missing -join "`n  - ")
Install them (CMake, Ninja and LLVM also come from winget; GLEW must be
built by your vcpkg checkout):
  winget install Kitware.CMake Ninja-build.Ninja LLVM.LLVM
  vcpkg install glew:$(Get-VcpkgTriplet)
  `$env:VCPKG_INSTALLATION_ROOT = '<your vcpkg folder>'
To build without MilkDrop instead, run without -WithMilkDrop.
"@)
    }
    $buildMilkDrop = $true
  } elseif (-not $WithoutMilkDrop) {
    $missing = Test-MilkDropTools
    if ($missing) {
      Write-Note "MilkDrop is left out: $($missing -join ', ') not found."
      Write-Note 'Run with -WithMilkDrop (after installing them) to include it.'
    } else {
      $buildMilkDrop = $true
    }
  }
}

# --- Build ----------------------------------------------------------------
if (-not $RegisterOnly) {
  if ($buildMilkDrop -and -not $env:CARGO_TARGET_DIR -and $root.Length -gt 48) {
    # libprojectM's build tree overflows the 260-character path limit
    # from a deep checkout (this repo's own Windows job builds at C:\t
    # for the same reason; see takt.yml). Give it a short target folder.
    $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'SpotifastBuild\target'
    $builtExe = Join-Path $env:CARGO_TARGET_DIR "release\$exeName"
    Write-Note "Long checkout path: building into $env:CARGO_TARGET_DIR"
  }
  if ($buildMilkDrop -and -not $env:CMAKE_GENERATOR -and (Find-Tool 'ninja.exe')) {
    # The generator CI uses; projectm-sys's default (Visual Studio 2022)
    # is unavailable on newer Visual Studio installs.
    $env:CMAKE_GENERATOR = 'Ninja'
  }
  $cargoArgs = @('build', '--locked', '--release')
  if (-not $buildMilkDrop) {
    # Default features minus MilkDrop: keeps Soloist's native Windows
    # audio (visualizers), Lucid and Spicy Lyrics, and needs no CMake,
    # libclang or vcpkg.
    $cargoArgs += '--no-default-features', '--features', 'soloist-native-audio,lucid,spicy-lyrics'
  }
  Write-Step "Building Spotifast from $root ..."
  if ($miseExe) {
    & $miseExe exec -- cargo @cargoArgs
  } else {
    & $cargoExe @cargoArgs
  }
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)." }
}

$sourceExe = $builtExe
if (-not (Test-Path $sourceExe)) {
  if (-not (Test-Path $installedExe)) {
    throw "No executable was produced at $builtExe."
  }
  Write-Note "No fresh build found; registering the installed copy at $installedExe."
  $sourceExe = $installedExe
}

# --- Install --------------------------------------------------------------
Write-Step "Installing to $InstallDir ..."
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

# Clear copies an interrupted earlier run renamed aside. A copy that is
# still running cannot be deleted yet; the next run removes it.
Get-ChildItem $InstallDir -Filter "$exeName.old-*" -ErrorAction SilentlyContinue |
  ForEach-Object { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue }

# Windows locks a running executable, so a plain overwrite fails while
# Spotifast is open. Ask it to close first (it may keep playing from the
# tray and stay open); if it does, rename the running file aside. Renaming
# a running executable is allowed, and the old copy keeps running from the
# old name until it exits, exactly like the shipped installer handles it.
$running = Get-CimInstance Win32_Process -Filter "Name = '$exeName'" -ErrorAction SilentlyContinue |
  Where-Object { $_.ExecutablePath -eq $installedExe }
foreach ($process in $running) {
  try {
    $wantsClose = Get-Process -Id $process.ProcessId -ErrorAction Stop
    $null = $wantsClose.CloseMainWindow()
  } catch { }
}
if ($running) {
  $still = $running
  $deadline = (Get-Date).AddSeconds(5)
  while ((Get-Date) -lt $deadline) {
    $still = Get-CimInstance Win32_Process -Filter "Name = '$exeName'" -ErrorAction SilentlyContinue |
      Where-Object { $_.ExecutablePath -eq $installedExe }
    if (-not $still) { break }
    Start-Sleep -Milliseconds 250
  }
  if ($still) {
    $aside = "$installedExe.old-$(Get-Date -Format 'yyyyMMddHHmmss')"
    Write-Note "Installed copy is still running; setting it aside as $(Split-Path $aside -Leaf)."
    Move-Item $installedExe $aside -Force
  }
}

# Install beside the destination and rename over it, so an interrupted
# update never leaves a truncated executable.
$tmpExe = Join-Path $InstallDir ".$exeName.tmp-$PID"
Copy-Item $sourceExe $tmpExe -Force
Move-Item $tmpExe $installedExe -Force
if (Test-Path $iconSource) { Copy-Item $iconSource (Join-Path $InstallDir 'spotifast.ico') -Force }

# --- Start menu shortcut: this is what Windows Search indexes -------------
# The shipped MSI puts exactly this shortcut in the per-user Start menu
# (packaging\windows\spotifast.wxs); its file name is the name Search
# matches, and the folder is one Search always scans. No AppUserModelID
# is set, matching the installer: the app derives grouping from the exe.
function New-Shortcut([string]$Path, [string]$Target, [string]$WorkingDirectory) {
  New-Item -ItemType Directory -Force -Path (Split-Path $Path -Parent) | Out-Null
  $shell = New-Object -ComObject WScript.Shell
  $shortcut = $shell.CreateShortcut($Path)
  $shortcut.TargetPath = $Target
  $shortcut.WorkingDirectory = $WorkingDirectory
  $shortcut.IconLocation = "$Target,0"
  $shortcut.Description = 'Spotifast'
  $shortcut.Save()
  [System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell) | Out-Null
}

function Notify-Shell([string]$Path) {
  # Tell Explorer (and through it the Start experience / Search) that a
  # shortcut appeared or changed right now, instead of leaving the new
  # entry to whatever watcher notices it later.
  if (-not ([System.Management.Automation.PSTypeName]'Spotifast.ShellNotify').Type) {
    Add-Type -Namespace Spotifast -Name ShellNotify -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
public static extern void SHChangeNotify(int wEventId, int uFlags, string dwItem1, string dwItem2);
'@
  }
  # SHCNE_CREATE = 0x2, SHCNE_UPDATEDIR = 0x1000; SHCNF_PATH|SHCNF_FLUSH.
  [Spotifast.ShellNotify]::SHChangeNotify(0x2, 0x1001, $Path, $null)
  $folder = Split-Path $Path -Parent
  [Spotifast.ShellNotify]::SHChangeNotify(0x1000, 0x1001, $folder, $null)
}

# --- spotify: scheme (opt-in; mirrors the installer's registration) -------
if ($RegisterSpotifyScheme) {
  $classes = 'HKCU:\Software\Classes\spotify'
  New-Item -Force -Path $classes | Out-Null
  New-Item -Force -Path "$classes\DefaultIcon" | Out-Null
  New-Item -Force -Path "$classes\shell\open\command" | Out-Null
  Set-ItemProperty $classes -Name '(default)' -Value 'URL:Spotify link'
  Set-ItemProperty $classes -Name 'URL Protocol' -Value ''
  Set-ItemProperty "$classes\DefaultIcon" -Name '(default)' -Value "`"$installedExe`",0"
  Set-ItemProperty "$classes\shell\open\command" -Name '(default)' -Value "`"$installedExe`" `"%1`""
  Write-Note 'Registered the spotify: link scheme for this user.'
}

Write-Step 'Registering with the Start menu (Windows Search)...'
$startShortcut = Join-Path $ProgramsDir 'Spotifast.lnk'
New-Shortcut $startShortcut $installedExe $InstallDir
Notify-Shell $startShortcut

if ($DesktopShortcut) {
  $desktopShortcut = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Spotifast.lnk'
  New-Shortcut $desktopShortcut $installedExe $InstallDir
  Notify-Shell $desktopShortcut
  Write-Note "Desktop shortcut: $desktopShortcut"
}

# --- Verify ---------------------------------------------------------------
$shell = New-Object -ComObject WScript.Shell
$check = $shell.CreateShortcut($startShortcut)
if ($check.TargetPath -ne $installedExe) {
  throw "Start menu shortcut does not point at $installedExe (found '$($check.TargetPath)')."
}
[System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell) | Out-Null

$version = (Get-Item $installedExe).VersionInfo.ProductVersion
if (-not $version) {
  # Fall back to asking the binary. That works from a terminal because
  # the app attaches to its parent console for argument launches.
  $version = (& $installedExe --version 2>$null | Select-Object -First 1)
}
if (-not $version) { $version = 'installed' }

$search = Get-Service WSearch -ErrorAction SilentlyContinue
if ($search -and $search.Status -ne 'Running') {
  Write-Note 'Note: the Windows Search service is not running, so typing in Start may not find new shortcuts until it runs.'
}

Write-Host "Installed Spotifast $version"
Write-Host "Shortcut: $startShortcut"
Write-Host 'Type "Spotifast" in Start search to launch it.'
Write-Host 'Restart Spotifast to use the new build.'

if ($Launch) { Start-Process $installedExe }
