param([Parameter(Mandatory=$true)][ValidateSet("setup","build","web","desktop","test","cargo","npm","node","dev","release","installer","preview")][string]$Task,[Parameter(ValueFromRemainingArguments=$true)][string[]]$Options)
$ErrorActionPreference="Stop"
Set-Location $PSScriptRoot
$work=Join-Path $PSScriptRoot ".local"
$env:CARGO_HOME="$work\cargo"
$env:CARGO_TARGET_DIR="$work\target"
$env:npm_config_cache="$work\npm"
$env:TEMP="$work\tmp"
$env:TMP=$env:TEMP
$env:npm_config_audit="false"
$env:npm_config_fund="false"
$env:CARGO_HTTP_MULTIPLEXING="false"
$env:CARGO_BUILD_JOBS="6"
$env:CARGO_INCREMENTAL="0"
$env:npm_config_fetch_retries="2"
New-Item -ItemType Directory -Force -Path $env:TEMP,$env:CARGO_HOME,$env:npm_config_cache | Out-Null
switch($Task){
  "setup" {npm.cmd ci}
  "web" {npm.cmd run build}
  "preview" {
    npm.cmd run build
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    npm.cmd exec -- tauri build --ci --bundles nsis --config src-tauri/preview.conf.json -- --locked --offline
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    $config=Get-Content -LiteralPath src-tauri/preview.conf.json -Raw | ConvertFrom-Json
    $file="$($config.productName)_$($config.version)_x64-setup.exe"
    $output=Join-Path $PSScriptRoot "release/preview"
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    Copy-Item -LiteralPath "$work/target/release/bundle/nsis/$file" -Destination $output -Force
  }
  "installer" {
    npm.cmd run build
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    npm.cmd exec -- tauri build --ci --bundles nsis
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    New-Item -ItemType Directory -Force -Path "$PSScriptRoot/release" | Out-Null
    $version=(Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
    # Numeric SemVer build metadata is the fourth component of the public Windows version.
    $releaseVersion=$version -replace '\+([0-9]+)$', '.$1'
    $installer="$work/target/release/bundle/nsis/LexLedger_${version}_x64-setup.exe"
    if (!(Test-Path -LiteralPath $installer)) { throw "No installer produced for version $version" }
    Copy-Item -LiteralPath $installer -Destination "$PSScriptRoot/release/LexLedger_${releaseVersion}_x64-setup.exe" -Force
  }
  "build" {npm.cmd run desktop}
  "release" {
    npm.cmd run build
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    cargo build --manifest-path src-tauri/Cargo.toml --release --locked
    if ($LASTEXITCODE) {exit $LASTEXITCODE}
    New-Item -ItemType Directory -Force -Path "$PSScriptRoot/release" | Out-Null
    Copy-Item -LiteralPath "$work/target/release/lexledger.exe" -Destination "$PSScriptRoot/release/单词簿.exe" -Force
    Copy-Item -LiteralPath "$PSScriptRoot/LICENSE" -Destination "$PSScriptRoot/release/LICENSE" -Force
    Copy-Item -LiteralPath "$PSScriptRoot/crates/lexledger-core/TS-FSRS-LICENSE.txt" -Destination "$PSScriptRoot/release" -Force
    New-Item -ItemType Directory -Force -Path "$PSScriptRoot/release/lexicons" | Out-Null
    Get-ChildItem -LiteralPath "$PSScriptRoot/lexicons" -File | Where-Object { $_.Name -eq "NOTICE.txt" -or $_.Name -like "LICENSE-*.txt" -or $_.Name -like "*.tsv.gz" } | Copy-Item -Destination "$PSScriptRoot/release/lexicons" -Force
    Set-Content -LiteralPath "$PSScriptRoot/release/portable.flag" -Value "Keep this file next to the executable to store your data in ./data."
  }
  "desktop" {& "$work\target\debug\lexledger.exe"}
  "test" {npm.cmd test}
  "dev" {npm.cmd run dev}
  "cargo" {cargo @Options}
  "node" {node @Options}
  "npm" {npm.cmd @Options}
}
exit $LASTEXITCODE
