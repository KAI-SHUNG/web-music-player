#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAILED=0

check_forbidden() {
  local label="$1"
  local pattern="$2"
  shift 2
  local files=("$@")
  for f in "${files[@]}"; do
    [ -f "$f" ] || continue
    if grep -E "$pattern" "$f" >/dev/null 2>&1; then
      echo "ERROR [$label]: forbidden pattern found in $f"
      grep -En "$pattern" "$f"
      FAILED=1
    fi
  done
}

check_max_lines() {
  local label="$1"
  local max_lines="$2"
  shift 2
  local files=("$@")
  for f in "${files[@]}"; do
    [ -f "$f" ] || continue
    local count
    count=$(wc -l < "$f")
    if [ "$count" -gt "$max_lines" ]; then
      echo "ERROR [$label]: $f has $count lines (limit: $max_lines)"
      FAILED=1
    fi
  done
}

# 0. Root must not have a unified workspace Cargo.toml
if [ -f "$ROOT_DIR/Cargo.toml" ]; then
  echo "ERROR [root-workspace]: root Cargo.toml is forbidden (each app must keep an independent workspace)"
  FAILED=1
fi

# 1. Cross-app dependency checks
if [ -d "$ROOT_DIR/music-player-server" ]; then
  mapfile -t SERVER_TOMLS < <(find "$ROOT_DIR/music-player-server" -name Cargo.toml)
  check_forbidden "server-deps" "music-player-web|music-player-win|music-client|music-ui" "${SERVER_TOMLS[@]}"
fi

if [ -d "$ROOT_DIR/music-player-web" ]; then
  mapfile -t WEB_TOMLS < <(find "$ROOT_DIR/music-player-web" -name Cargo.toml)
  check_forbidden "web-deps" "music-player-server|music-player-win" "${WEB_TOMLS[@]}"
fi

if [ -d "$ROOT_DIR/music-player-win" ]; then
  mapfile -t WIN_TOMLS < <(find "$ROOT_DIR/music-player-win" -name Cargo.toml)
  check_forbidden "win-deps" "music-player-server|music-player-web" "${WIN_TOMLS[@]}"
  if [ -f "$ROOT_DIR/music-player-win/ui/Cargo.toml" ]; then
    check_forbidden "win-ui-deps" "music-client|reqwest" "$ROOT_DIR/music-player-win/ui/Cargo.toml"
  fi
fi

if [ -d "$ROOT_DIR/music-player-shared" ]; then
  mapfile -t SHARED_TOMLS < <(find "$ROOT_DIR/music-player-shared" -name Cargo.toml)
  check_forbidden "shared-deps" "music-player-server|music-player-web|music-player-win" "${SHARED_TOMLS[@]}"

  check_forbidden "shared-lightweight" "\b(regex|tokio|sqlx|web-sys|tauri)\b" \
    "$ROOT_DIR/music-player-shared/crates/music-protocol/Cargo.toml" \
    "$ROOT_DIR/music-player-shared/crates/music-core/Cargo.toml"
fi

# 2. Server layer boundary checks
if [ -d "$ROOT_DIR/music-player-server/src/store" ]; then
  mapfile -t SERVER_STORE < <(find "$ROOT_DIR/music-player-server/src/store" -name "*.rs")
  check_forbidden "server-store-boundary" "Argon2|Hmac|SecretKey|lofty|image::|EventHub|validate_" "${SERVER_STORE[@]}"
fi

if [ -d "$ROOT_DIR/music-player-server/src/api" ]; then
  mapfile -t SERVER_API < <(find "$ROOT_DIR/music-player-server/src/api" -name "*.rs")
  check_forbidden "server-api-boundary" "SqliteStore|std::fs|tokio::fs|lofty" "${SERVER_API[@]}"
fi

if [ -d "$ROOT_DIR/music-player-server/src/service" ]; then
  mapfile -t SERVER_SERVICE < <(find "$ROOT_DIR/music-player-server/src/service" -name "*.rs")
  check_forbidden "server-service-boundary" "SqliteStore|FsMediaScanner|std::fs|tokio::fs|lofty|axum::" "${SERVER_SERVICE[@]}"
fi

# 3. Web/iOS layer & AudioContext red-line checks
if [ -d "$ROOT_DIR/music-player-web/app/src" ]; then
  mapfile -t WEB_ALL < <(find "$ROOT_DIR/music-player-web/app/src" -name "*.rs")
  check_forbidden "web-no-audiocontext" "AudioContext|create_media_element_source" "${WEB_ALL[@]}"
fi

if [ -d "$ROOT_DIR/music-player-web/app/src/pages" ]; then
  mapfile -t WEB_PAGES < <(find "$ROOT_DIR/music-player-web/app/src/pages" -name "*.rs")
  check_forbidden "web-pages-boundary" "music_client|\.client\(|HtmlAudioElement|AudioContext|MediaSession|local_storage|session_storage|request_animation_frame|scroll_top|parse_lrc" "${WEB_PAGES[@]}"
  check_max_lines "web-pages-lines" 250 "${WEB_PAGES[@]}"
fi

if [ -f "$ROOT_DIR/music-player-web/app/src/backend.rs" ]; then
  check_forbidden "web-backend-no-leak" "pub fn client\(" "$ROOT_DIR/music-player-web/app/src/backend.rs"
fi

# 4. Windows UI boundary checks
if [ -d "$ROOT_DIR/music-player-win/ui/src" ]; then
  mapfile -t WIN_UI < <(find "$ROOT_DIR/music-player-win/ui/src" -name "*.rs")
  check_forbidden "win-ui-boundary" "music_client|reqwest|HtmlAudioElement" "${WIN_UI[@]}"
fi

if [ -d "$ROOT_DIR/music-player-win/ui/src/views" ]; then
  mapfile -t WIN_VIEWS < <(find "$ROOT_DIR/music-player-win/ui/src/views" -name "*.rs")
  check_max_lines "win-views-lines" 250 "${WIN_VIEWS[@]}"
fi

if [ "$FAILED" -ne 0 ]; then
  echo "Decoupling check FAILED."
  exit 1
fi

echo "Decoupling check PASSED."
