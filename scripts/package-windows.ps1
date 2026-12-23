# Build Windows release artifacts: portable .zip and NSIS installer .exe.
param(
    [string]$BinDir = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$cargo = Get-Content (Join-Path $Root "Cargo.toml") -Raw
$version = $env:MATHCRAFT_VERSION
if (-not $version) {
    $m = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $m.Success) { throw "Could not read workspace version from Cargo.toml" }
    $version = $m.Groups[1].Value
}

if (-not $SkipBuild) {
    cargo build --release --locked -p mathcraft -p mathcraft-cas
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

if (-not $BinDir) { $BinDir = Join-Path $Root "target\release" }
$exe = Join-Path $BinDir "mathcraft.exe"
$cli = Join-Path $BinDir "mathcraft-cas.exe"
if (-not (Test-Path $exe)) { throw "Missing $exe" }
if (-not (Test-Path $cli)) { throw "Missing $cli" }

$dist = Join-Path $Root "dist\release"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$stageRoot = Join-Path $Root "target\windows-package"
$stage = Join-Path $stageRoot "MathCraft"
Remove-Item -Recurse -Force -Path $stageRoot -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $exe (Join-Path $stage "mathcraft.exe")
Copy-Item $cli (Join-Path $stage "mathcraft-cas.exe")
Copy-Item (Join-Path $Root "README.md") (Join-Path $stage "README.md")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $stage "LICENSE")

$portable = Join-Path $dist "mathcraft-$version-windows-x86_64-portable.zip"
Remove-Item -Force -Path $portable -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $portable -CompressionLevel Optimal
Write-Host "wrote $portable"

if (-not (Get-Command makensis -ErrorAction SilentlyContinue)) {
    foreach ($candidate in @("C:\Program Files (x86)\NSIS\makensis.exe", "C:\Program Files\NSIS\makensis.exe")) {
        if (Test-Path $candidate) {
            $env:Path = (Split-Path $candidate) + ";" + $env:Path
            break
        }
    }
}
$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { throw "makensis not found; install NSIS first" }

$setup = Join-Path $dist "mathcraft-$version-windows-x86_64-setup.exe"
Remove-Item -Force -Path $setup -ErrorAction SilentlyContinue
$icon = Join-Path $Root "assets\app-icon\mathcraft.ico"
$nsi = Join-Path $Root "packaging\windows\installer.nsi"
& $makensis "/DVERSION=$version" "/DSRCDIR=$stage" "/DICON=$icon" "/DOUTFILE=$setup" $nsi
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $setup)) { throw "NSIS build failed" }
Write-Host "wrote $setup"

Get-ChildItem $dist | Select-Object Name, Length
