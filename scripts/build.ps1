<#
.SYNOPSIS
  Builds PromitRGB and, on Windows, our OpenRGB fork next to it. Optionally checks the
  tree and packages a release zip.

.DESCRIPTION
  1. Fetches the OpenRGB submodule if it's missing.
  2. Windows: builds openrgb-server, our OpenRGB fork without its user interface
     (qmake + jom or nmake, MSVC; Qt only to run qmake), and copies it to
     target\<profile>\openrgb\, where PromitRGB looks first. -OpenRGBGui also builds
     the full OpenRGB, with its window, into the fork's release\ folder.
  3. Builds PromitRGB with cargo.
  4. -Check: rustfmt, clippy, tests, and cargo-deny (if installed), as CI does.
  5. -Package: dist\PromitRGB-<version>-<platform>\ and a zip of it, with PromitRGB,
     OpenRGB (Windows), and THIRD_PARTY_LICENSES.html (needs cargo-about).

  Works in Windows PowerShell 5.1 and PowerShell 7, on Windows and (without OpenRGB)
  on Linux and macOS.

.EXAMPLE
  scripts\build.ps1                 # release build of both
.EXAMPLE
  scripts\build.ps1 -Check -Package # what the release workflow runs
.EXAMPLE
  scripts\build.ps1 -SkipOpenRGB -CargoProfile debug
#>
[CmdletBinding()]
param(
  # Cargo profile; OpenRGB is always built as release.
  [ValidateSet("release", "debug")]
  [string]$CargoProfile = "release",
  # Skip building OpenRGB (it's still copied if already built).
  [switch]$SkipOpenRGB,
  # Also build the full OpenRGB, with its user interface (for looking at hardware).
  [switch]$OpenRGBGui,
  # Run formatting, lint, test and licence checks.
  [switch]$Check,
  # Make dist\ and a zip.
  [switch]$Package,
  # Qt for MSVC, e.g. C:\Qt\6.8.3\msvc2022_64. Defaults: $env:QT_ROOT_DIR (set by
  # install-qt-action), $env:QTDIR, then C:\Qt\6.8.3\msvc2022_64.
  [string]$QtDir
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Root = Split-Path -Parent $PSScriptRoot
$OpenRgbSrc = Join-Path $Root "openrgb"
$Target = Join-Path (Join-Path $Root "target") $CargoProfile
$OnWindows = ($PSVersionTable.PSVersion.Major -lt 6) -or $IsWindows

function Step([string]$text) { Write-Host "`n==> $text" -ForegroundColor Cyan }

# Runs a native command and stops the script if it fails.
function Invoke-Native([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw "$exe $($arguments -join ' ') failed (exit $LASTEXITCODE)" }
}

function Get-Version {
  $toml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
  if ($toml -match '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { return $Matches[1] }
  throw "no version in [workspace.package] in Cargo.toml"
}

# ---- 1. submodule ----

# Only needed to build or package OpenRGB, which happens on Windows.
$needOpenRgb = $OnWindows -and (-not $SkipOpenRGB -or $Package)
if ($needOpenRgb -and -not (Test-Path (Join-Path $OpenRgbSrc "OpenRGB.pro"))) {
  Step "Fetching the OpenRGB submodule"
  Push-Location $Root
  try { Invoke-Native git @("submodule", "update", "--init", "--recursive") } finally { Pop-Location }
}

# ---- 2. OpenRGB (Windows) ----

function Find-Qt {
  $candidates = @($QtDir, $env:QT_ROOT_DIR, $env:QTDIR, "C:\Qt\6.8.3\msvc2022_64") |
    Where-Object { $_ }
  foreach ($c in $candidates) {
    if (Test-Path (Join-Path $c "bin\qmake.exe")) { return (Resolve-Path $c).Path }
  }
  throw "Qt for MSVC not found (looked in: $($candidates -join ', ')). Pass -QtDir."
}

# Visual Studio's locator (Windows only: there's no ProgramFiles(x86) elsewhere).
$vswhere = if ($OnWindows) {
  Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
}

function Find-VcVars {
  if (-not (Test-Path $vswhere)) { throw "Visual Studio not found (no vswhere.exe)" }
  $need = @("-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
    "-property", "installationPath")
  # Prefer Visual Studio 2022, which Qt's msvc2022 build targets; else the newest.
  $vs = & $vswhere -latest -version "[17.0,18.0)" @need
  if (-not $vs) { $vs = & $vswhere -latest @need }
  if (-not $vs) { throw "Visual Studio with the C++ x64 tools not found" }
  $vs = @($vs)[0]
  $vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvarsall.bat"
  if (-not (Test-Path $vcvars)) { throw "vcvarsall.bat not found in $vs" }
  return $vcvars
}

function Find-Jom([string]$qt) {
  $onPath = Get-Command jom -ErrorAction SilentlyContinue
  if ($onPath) { return $onPath.Source }
  # Qt's installer puts jom in <Qt root>\Tools\QtCreator\bin\jom or C:\Qt\jom.
  $qtRoot = Split-Path (Split-Path $qt)
  foreach ($c in @("C:\Qt\jom\jom.exe", (Join-Path $qtRoot "Tools\QtCreator\bin\jom\jom.exe"))) {
    if (Test-Path $c) { return $c }
  }
  return $null
}

$OpenRgbOut = Join-Path $OpenRgbSrc "release-server"
$ServerExe = "openrgb-server.exe"

if ($OnWindows -and -not $SkipOpenRGB) {
  Step "Building OpenRGB"
  $qt = Find-Qt
  $vcvars = Find-VcVars
  $jom = Find-Jom $qt
  $make = if ($jom) { "`"$jom`"" } else { "nmake" }
  Write-Host "Qt: $qt"
  Write-Host "MSVC: $vcvars"
  Write-Host "make: $make"
  $deploy = "windeployqt --no-quick-import --no-translations --no-system-d3d-compiler " +
    "--no-compiler-runtime --no-opengl-sw --no-network .\release\"
  # The server and the full program each get their own makefile and output folder.
  $server = "qmake OpenRGB.pro CONFIG-=debug_and_release CONFIG+=release CONFIG+=server " +
    "-o Makefile.server && $make -f Makefile.server"
  $gui = "qmake OpenRGB.pro CONFIG-=debug_and_release CONFIG+=release && $make && $deploy"
  $builds = if ($OpenRGBGui) { "$server && $gui" } else { $server }
  # vcvarsall sets up the environment for one cmd session, so the whole build runs in it.
  # It starts from a short PATH (Windows, vswhere for vcvarsall itself, and git for
  # OpenRGB's version string): a long
  # inherited PATH plus what vcvarsall adds can pass cmd's 8191-character limit.
  $git = Split-Path (Get-Command git).Source
  $basePath = "$env:SystemRoot\system32;$env:SystemRoot;$env:SystemRoot\System32\Wbem;" +
    "$env:SystemRoot\System32\WindowsPowerShell\v1.0;$(Split-Path $vswhere);$git"
  $cmd = "set `"PATH=$basePath`" && call `"$vcvars`" x64 >nul && set `"PATH=$qt\bin;!PATH!`" && " +
    $builds
  Push-Location $OpenRgbSrc
  # /v:on: !PATH! is read when that command runs, after vcvarsall; %PATH% would be read
  # when cmd parses the line, before it.
  try { Invoke-Native cmd.exe @("/d", "/v:on", "/c", $cmd) } finally { Pop-Location }
}

if ($OnWindows) {
  if (Test-Path (Join-Path $OpenRgbOut $ServerExe)) {
    Step "Copying openrgb-server to $Target\openrgb"
    $dest = Join-Path $Target "openrgb"
    New-Item -ItemType Directory -Force $dest | Out-Null
    # /MIR keeps the copy identical to the build; robocopy's exit codes below 8 are success.
    & robocopy $OpenRgbOut $dest /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "copying OpenRGB failed (robocopy exit $LASTEXITCODE)" }
    $global:LASTEXITCODE = 0
  } elseif (-not $SkipOpenRGB) {
    throw "$ServerExe wasn't built"
  } else {
    Write-Warning "OpenRGB isn't built; PromitRGB will look for an installed one"
  }
} else {
  Write-Host "Not on Windows: skipping OpenRGB (install it from your distribution)."
}

# ---- 3. PromitRGB ----

[string[]]$profileArgs = if ($CargoProfile -eq "release") { @("--release") } else { @() }

Step "Building PromitRGB ($CargoProfile)"
Push-Location $Root
try {
  Invoke-Native cargo (@("build", "-p", "promitrgb") + $profileArgs)
} finally { Pop-Location }

# ---- 4. checks ----

if ($Check) {
  Push-Location $Root
  try {
    Step "Checking formatting"
    Invoke-Native cargo @("fmt", "--all", "--check")
    Step "Linting ($CargoProfile)"
    Invoke-Native cargo (@("clippy", "--workspace", "--all-features", "--all-targets") + $profileArgs + @("--", "-D", "warnings"))
    Step "Testing ($CargoProfile)"
    Invoke-Native cargo (@("test", "--workspace", "--all-features") + $profileArgs)
    if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
      Step "Checking licences"
      Invoke-Native cargo @("deny", "check", "licenses", "bans", "sources")
    } else {
      Write-Warning "cargo-deny isn't installed; skipping the licence check (cargo install cargo-deny)"
    }
  } finally { Pop-Location }
}

# ---- 5. package ----

if ($Package) {
  $version = Get-Version
  $platform = if ($OnWindows) { "windows-x64" } elseif ($IsMacOS) { "macos" } else { "linux-x64" }
  $name = "PromitRGB-$version-$platform"
  $dist = Join-Path $Root "dist"
  $out = Join-Path $dist $name
  Step "Packaging $name"
  if (Test-Path $out) { Remove-Item -Recurse -Force $out }
  New-Item -ItemType Directory -Force $out | Out-Null

  $exe = if ($OnWindows) { "promitrgb.exe" } else { "promitrgb" }
  Copy-Item (Join-Path $Target $exe) $out
  foreach ($f in @("LICENSE", "README.md", "THIRD_PARTY.md")) { Copy-Item (Join-Path $Root $f) $out }

  # One file with every Rust dependency's licence (cargo-about, configured in about.toml).
  if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    throw "cargo-about isn't installed (cargo install cargo-about --locked --features cli)"
  }
  Push-Location $Root
  try {
    Invoke-Native cargo @("about", "generate", "--fail", "about.hbs", "-o",
      (Join-Path $out "THIRD_PARTY_LICENSES.html"))
  } finally { Pop-Location }
  Copy-Item (Join-Path $Root "crates\promitrgb\assets\icons\LICENSE-LUCIDE") $out

  if ($OnWindows) {
    $orgb = Join-Path $Target "openrgb"
    if (-not (Test-Path (Join-Path $orgb $ServerExe))) { throw "openrgb-server isn't built; can't package it" }
    Copy-Item -Recurse $orgb (Join-Path $out "openrgb")
    Copy-Item (Join-Path $OpenRgbSrc "LICENSE") (Join-Path $out "openrgb\LICENSE")
    # GPL: say exactly where this OpenRGB's source is.
    Push-Location $OpenRgbSrc
    try { $sha = (& git rev-parse HEAD).Trim() } finally { Pop-Location }
    $url = ((& git -C $Root config --file .gitmodules submodule.openrgb.url) -replace '\.git$', '').Trim()
    @(
      "OpenRGB is free software under the GNU General Public License, version 2 or later",
      "(see LICENSE in this folder). It is a separate program: PromitRGB talks to it over",
      "OpenRGB's network protocol and contains none of its code.",
      "",
      "This copy was built from:",
      "  $url/tree/$sha",
      "",
      "That is a fork of https://gitlab.com/CalcProgrammer1/OpenRGB, built as openrgb-server:",
      "OpenRGB without its user interface. The source for this exact build is at the",
      "address above."
    ) | Set-Content (Join-Path $out "openrgb\SOURCE.txt") -Encoding UTF8
  }

  $zip = Join-Path $dist "$name.zip"
  if (Test-Path $zip) { Remove-Item -Force $zip }
  Compress-Archive -Path $out -DestinationPath $zip
  Write-Host "Packaged $zip"
}

Step "Done"
Write-Host "PromitRGB: $(Join-Path $Target $(if ($OnWindows) { 'promitrgb.exe' } else { 'promitrgb' }))"
