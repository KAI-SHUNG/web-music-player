$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$script:Failed = $false

function Test-Forbidden {
    param(
        [string]$Label,
        [string]$Pattern,
        [string[]]$Files
    )
    foreach ($file in $Files) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $matches = Select-String -Path $file -Pattern $Pattern -CaseSensitive:$false
        if ($matches) {
            Write-Host "ERROR [$Label]: forbidden pattern found in $file" -ForegroundColor Red
            foreach ($m in $matches) {
                Write-Host ("  L{0}: {1}" -f $m.LineNumber, $m.Line.Trim())
            }
            $script:Failed = $true
        }
    }
}

function Test-MaxLines {
    param(
        [string]$Label,
        [int]$MaxLines,
        [string[]]$Files
    )
    foreach ($file in $Files) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $count = (Get-Content -LiteralPath $file | Measure-Object -Line).Lines
        if ($count -gt $MaxLines) {
            Write-Host "ERROR [$Label]: $file has $count lines (limit: $MaxLines)" -ForegroundColor Red
            $script:Failed = $true
        }
    }
}

function Get-FilesSafe {
    param([string]$Dir, [string]$Filter)
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return @() }
    return @(Get-ChildItem -LiteralPath $Dir -Recurse -File -Filter $Filter | ForEach-Object { $_.FullName })
}

# 0. Root must not have a unified Cargo.toml
if (Test-Path -LiteralPath (Join-Path $RootDir "Cargo.toml") -PathType Leaf) {
    Write-Host "ERROR [root-workspace]: root Cargo.toml is forbidden" -ForegroundColor Red
    $script:Failed = $true
}

# 1. Cross-app Cargo dependency checks
Test-Forbidden "server-deps" "music-player-web|music-player-win|music-client|music-ui" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-server") "Cargo.toml")

Test-Forbidden "web-deps" "music-player-server|music-player-win" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-web") "Cargo.toml")

Test-Forbidden "win-deps" "music-player-server|music-player-web" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-win") "Cargo.toml")

Test-Forbidden "win-ui-deps" "music-client|reqwest" @(
    (Join-Path $RootDir "music-player-win\ui\Cargo.toml")
)

Test-Forbidden "shared-deps" "music-player-server|music-player-web|music-player-win" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-shared") "Cargo.toml")

Test-Forbidden "shared-lightweight" "\b(regex|tokio|sqlx|web-sys|tauri)\b" @(
    (Join-Path $RootDir "music-player-shared\crates\music-protocol\Cargo.toml"),
    (Join-Path $RootDir "music-player-shared\crates\music-core\Cargo.toml")
)

# 2. Server layer boundaries
Test-Forbidden "server-store-boundary" "Argon2|Hmac|SecretKey|lofty|image::|EventHub|validate_" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-server\src\store") "*.rs")

Test-Forbidden "server-api-boundary" "SqliteStore|std::fs|tokio::fs|lofty" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-server\src\api") "*.rs")

Test-Forbidden "server-service-boundary" "SqliteStore|FsMediaScanner|std::fs|tokio::fs|lofty|axum::" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-server\src\service") "*.rs")

# 3. Web/iOS boundaries & AudioContext red line
Test-Forbidden "web-no-audiocontext" "AudioContext|create_media_element_source" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-web\app\src") "*.rs")

$webPages = Get-FilesSafe (Join-Path $RootDir "music-player-web\app\src\pages") "*.rs"
Test-Forbidden "web-pages-boundary" "music_client|\.client\(|HtmlAudioElement|AudioContext|MediaSession|local_storage|session_storage|request_animation_frame|scroll_top|parse_lrc" $webPages
Test-MaxLines "web-pages-lines" 250 $webPages

Test-Forbidden "web-backend-no-leak" "pub fn client\(" @(
    (Join-Path $RootDir "music-player-web\app\src\backend.rs")
)

# 4. Windows UI boundaries
Test-Forbidden "win-ui-boundary" "music_client|reqwest|HtmlAudioElement" `
    (Get-FilesSafe (Join-Path $RootDir "music-player-win\ui\src") "*.rs")

Test-MaxLines "win-views-lines" 250 `
    (Get-FilesSafe (Join-Path $RootDir "music-player-win\ui\src\views") "*.rs")

if ($script:Failed) {
    Write-Host "Decoupling check FAILED." -ForegroundColor Red
    exit 1
}

Write-Host "Decoupling check PASSED." -ForegroundColor Green
