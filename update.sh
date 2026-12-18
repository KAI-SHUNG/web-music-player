#!/usr/bin/env bash
set -euo pipefail

cd -- "${MUSIC_PLAYER_REPO_DIR:-$(dirname -- "${BASH_SOURCE[0]}")}"

echo "==> [1/2] Pulling the deployment branch..."
tracked_changes="$(git status --porcelain --untracked-files=no)"
if [[ -n "$tracked_changes" ]]; then
    echo "Deployment checkout has tracked changes. Commit or stash them before updating." >&2
    exit 1
fi
git pull --ff-only

echo "==> [2/2] Restarting music-player.service..."
sudo systemctl restart music-player.service
systemctl is-active music-player.service
git status --short
