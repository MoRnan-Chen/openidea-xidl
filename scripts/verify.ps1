# One-shot local verification mirroring the CI gate:
#   fmt check -> clippy -D warnings -> test -> openidea-plugin build/check -> wasm size budget
#
# Usage (from anywhere):
#   pwsh -File scripts/verify.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\verify.ps1
#
# Optional environment:
#   XIDL_CORPUS_ROOT  set to a directory of .xidl files to also run the corpus audit test.
param()

$ErrorActionPreference = "Stop"

# Toolchain location on the dev machine (override with existing env values if set).
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "C:\enviroment\Rust\.rustup" }
if (-not $env:CARGO_HOME)  { $env:CARGO_HOME  = "C:\enviroment\Rust\.cargo" }
$cargoBin = Join-Path $env:CARGO_HOME "bin"
if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }

$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

# Baseline wasm size (0.1.1): 278,264 bytes; allow +10%.
$wasmLimit = 306090

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "==> $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: $name (exit $LASTEXITCODE)" -ForegroundColor Red
        exit 1
    }
}

Invoke-Step "cargo fmt --check" { cargo fmt --all -- --check }
Invoke-Step "cargo clippy -D warnings" { cargo clippy --all-targets -- -D warnings }
Invoke-Step "cargo test" {
    cargo test
    if ($env:XIDL_CORPUS_ROOT) {
        Write-Host "XIDL_CORPUS_ROOT set: running corpus audit" -ForegroundColor Yellow
        cargo test --test corpus_audit -- --nocapture
    }
}
Invoke-Step "openidea-plugin build" { openidea-plugin build }
Invoke-Step "openidea-plugin check" { openidea-plugin check }

$wasm = Join-Path $repo "dist\plugin.wasm"
if (-not (Test-Path $wasm)) {
    Write-Host "FAILED: $wasm not found after build" -ForegroundColor Red
    exit 1
}
$size = (Get-Item $wasm).Length
Write-Host ("dist/plugin.wasm: {0} bytes (budget {1})" -f $size, $wasmLimit) -ForegroundColor Cyan
if ($size -gt $wasmLimit) {
    Write-Host "FAILED: wasm size exceeds budget" -ForegroundColor Red
    exit 1
}
Write-Host "OK: all checks passed" -ForegroundColor Green
