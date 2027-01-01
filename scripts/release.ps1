param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Notes = "DexNotch release update",
    [switch]$PublishGitHubRelease
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 1. Update APP_VERSION and USER_AGENT in src/config.rs + Cargo.toml
(Get-Content Cargo.toml) -replace '^version = ".*"', "version = `"$Version`"" | Set-Content Cargo.toml
$cfg = Get-Content src/config.rs -Raw
$cfg = $cfg -replace 'pub const APP_VERSION: &str = ".*";', "pub const APP_VERSION: &str = `"$Version`";"
$cfg = $cfg -replace 'DexNotch/[0-9]+\.[0-9]+\.[0-9]+', "DexNotch/$Version"
Set-Content src/config.rs $cfg -NoNewline

# 2. Run unit tests & build release binary
cargo test
if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$exe = Join-Path $root "target\release\dexnotch.exe"
$stage = Join-Path $root "target\release\DexNotch.exe"
Copy-Item $exe $stage -Force

$hash = (Get-FileHash $stage -Algorithm SHA256).Hash.ToLowerInvariant()
$size = (Get-Item $stage).Length
$dlUrl = "https://github.com/dexlabdev/DexNotch/releases/download/v$Version/DexNotch.exe"
$today = Get-Date -Format "yyyy-MM-dd"

$manifest = [ordered]@{
    version = $Version
    download_url = $dlUrl
    sha256 = $hash
    size_bytes = $size
    notes = $Notes
    published_at = $today
} | ConvertTo-Json -Depth 3

Set-Content (Join-Path $root "web\version.json") $manifest

Write-Host "Prepared v$Version (sha256=$hash, size=$size)"
if ($PublishGitHubRelease) {
    gh release create "v$Version" $stage --title "DexNotch v$Version" --notes $Notes
}
