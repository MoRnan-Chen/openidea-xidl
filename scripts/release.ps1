# One-shot release packaging for the XIDL Support plugin (OpenIDEA community marketplace).
#
# Steps: read version from plugin.toml -> test -> openidea-plugin build/check ->
#        signed pack -> openidea-plugin check <package> -> print SHA-256 ->
#        print next manual steps (git tag, GitHub Release, registry PR).
#
# The signing key is NEVER stored in the repository or printed by this script.
# Pass its path explicitly, or set XIDL_KEY_PATH:
#   pwsh -File scripts/release.ps1 -KeyPath C:\code\rust\keys\mornan-chen.key
#
# Prerequisite: `openidea-plugin` CLI matching the OpenIDEA release you target
# (see README "Development").
param(
    [string]$KeyPath = $env:XIDL_KEY_PATH,
    [string]$Publisher = "mornan-chen",
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "C:\enviroment\Rust\.rustup" }
if (-not $env:CARGO_HOME)  { $env:CARGO_HOME  = "C:\enviroment\Rust\.cargo" }
$cargoBin = Join-Path $env:CARGO_HOME "bin"
if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }

if (-not $KeyPath -or -not (Test-Path -LiteralPath $KeyPath)) {
    Write-Host "Missing signing key. Pass -KeyPath <file> or set XIDL_KEY_PATH." -ForegroundColor Red
    exit 1
}

$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "==> $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: $name (exit $LASTEXITCODE)" -ForegroundColor Red
        exit 1
    }
}

# Read version from plugin.toml (single source of truth for the package name).
$version = $null
Select-String -Path "plugin.toml" -Pattern '^version\s*=\s*"([^"]+)"' | ForEach-Object {
    if (-not $version) { $version = $_.Matches[0].Groups[1].Value }
}
if (-not $version) { Write-Host "FAILED: version not found in plugin.toml" -ForegroundColor Red; exit 1 }
$id = "mornan-chen.xidl"
$package = "$id-$version.oiplugin"
Write-Host "Plugin ${id} v${version}" -ForegroundColor Yellow

if (-not $SkipTests) {
    Invoke-Step "cargo test" { cargo test }
}

Invoke-Step "openidea-plugin build" { openidea-plugin build }
Invoke-Step "openidea-plugin check (folder)" { openidea-plugin check }
Invoke-Step "openidea-plugin pack (signed)" { openidea-plugin pack . --key $KeyPath --publisher $Publisher }

$pkgPath = Join-Path $repo $package
if (-not (Test-Path -LiteralPath $pkgPath)) {
    Write-Host "FAILED: expected package $package was not produced" -ForegroundColor Red
    exit 1
}
Invoke-Step "openidea-plugin check (package)" { openidea-plugin check $package }

$hash = (Get-FileHash -LiteralPath $pkgPath -Algorithm SHA256).Hash.ToLower()
Write-Host ""
Write-Host "Package : $package ($((Get-Item $pkgPath).Length) bytes)" -ForegroundColor Green
Write-Host "SHA-256 : $hash" -ForegroundColor Green
Write-Host ""
Write-Host "Next steps (manual):" -ForegroundColor Yellow
Write-Host "  1. Commit the version bump and push to main."
Write-Host "  2. git tag -a v$version -m `"XIDL Support $version`" ; git push origin main --tags"
Write-Host "  3. Create GitHub Release v$version on MoRnan-Chen/openidea-xidl and attach $package."
Write-Host "  4. In l0ng-ai/openidea-plugins (fork), append to plugins/mornan-chen.xidl.toml:"
Write-Host "       [[versions]]"
Write-Host "       version = `"$version`""
Write-Host "       package = `"https://github.com/MoRnan-Chen/openidea-xidl/releases/download/v$version/$package`""
Write-Host "       sha256 = `"$hash`""
Write-Host "     and open a pull request."
