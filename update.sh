#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
cd -- "${MUSIC_PLAYER_REPO_DIR:-$(dirname -- "${BASH_SOURCE[0]}")}"
repo_dir="$PWD"
server_dir="$repo_dir/music-player-server"
web_dir="$repo_dir/music-player-web"
web_dist="$web_dir/app/dist"
installed_dist=/usr/local/share/music-player/dist

for unit in music-player-server.service music-player-web.service; do
    if [[ "$(systemctl show --property=LoadState --value "$unit")" != loaded ]]; then
        echo "Install $unit before running this update script." >&2
        exit 1
    fi
done

echo "==> [1/5] Pulling the deployment branch..."
tracked_changes="$(git status --porcelain --untracked-files=no)"
if [[ -n "$tracked_changes" ]]; then
    echo "Deployment checkout has tracked changes. Commit or stash them before updating." >&2
    exit 1
fi
git pull --ff-only

echo "==> [2/5] Building music-player-server (release)..."
cd -- "$server_dir"
cargo build --release --locked --target-dir "$server_dir/target"

echo "==> [3/5] Building music-player-web-host and the Web app (release)..."
cd -- "$web_dir"
cargo build --release --locked --target-dir "$web_dir/target" -p music-player-web-host
cd -- "$web_dir/app"
trunk build --release --locked --dist "$web_dist"
test -f "$web_dist/index.html"

echo "==> [4/5] Installing binaries and Web assets..."
sudo install -m 0755 "$server_dir/target/release/music-player-server" /usr/local/bin/music-player-server
sudo install -m 0755 "$web_dir/target/release/music-player-web-host" /usr/local/bin/music-player-web-host
sudo install -d -m 0755 "$installed_dist"
sudo cp -R -- "$web_dist/." "$installed_dist/"

echo "==> [5/5] Restarting systemd services and verifying..."
sudo systemctl restart music-player-server.service music-player-web.service
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 --max-time 3 \
    "${MUSIC_PLAYER_SERVER_URL:-http://127.0.0.1:8081}/api/v1/readyz" >/dev/null
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 --max-time 3 \
    "${MUSIC_PLAYER_WEB_URL:-http://127.0.0.1:8080}/config.json" >/dev/null
echo "Update complete. Both services are healthy."
git -C "$repo_dir" status --short
