# Builds the Windows exe and wraps it in the setup program (installer/uulan.nsi):
#   dist\uulan.exe          the portable exe
#   dist\uulan-setup.exe    the installer: installs to Program Files, can install the system
#                           service, updates an installed copy
#
# Needs Rust (MSVC toolchain), the Windows SDK (GPUI compiles its shaders with its fxc.exe; it
# comes with the Visual Studio C++ build tools) and NSIS 3 (https://nsis.sourceforge.io).
#   -SkipBuild   package the last build in target\release as it is
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

$m = Select-String -Path client\Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1
$version = $m.Matches[0].Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "unexpected version '$version' in client\Cargo.toml" }

if (-not $SkipBuild) {
  cargo build --release -p uulan
  if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\uulan.exe dist\uulan.exe

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
  $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
  if (-not (Test-Path $makensis)) { throw 'makensis not found: install NSIS 3 (https://nsis.sourceforge.io)' }
}
& $makensis /V2 /WX /INPUTCHARSET UTF8 "/DVERSION=$version" "/DEXE=$PWD\dist\uulan.exe" "/DOUTFILE=$PWD\dist\uulan-setup.exe" installer\uulan.nsi
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }
"dist\uulan.exe, dist\uulan-setup.exe $version"
