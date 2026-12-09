#!/usr/bin/env bash
#
# Packages the Tauri Linux app (deb + AppImage) in a disposable container.
# No host packages are installed and no cargo output lands on the host root.
#
# Usage: bash apps/desktop/scripts/package-linux.sh [--no-build]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP="$ROOT/apps/desktop"
IMAGE="mail-agent-tauri-pack:trixie"
OUT="$APP/dist-native"

if ! command -v docker >/dev/null 2>&1; then
  echo "Docker is required for the no-sudo packaging path." >&2
  exit 1
fi

if [[ "${1:-}" != "--no-build" ]]; then
  docker build -t "$IMAGE" "$APP/native"
fi

mkdir -p "$OUT"
docker run --rm \
  --cpus=1 --memory=3g --memory-swap=3g \
  -e CARGO_BUILD_JOBS=1 -e CARGO_PROFILE_RELEASE_LTO=false \
  -v "$ROOT:/work" \
  -v "$OUT:/artifacts" \
  -e TAURI_BUNDLES="${TAURI_BUNDLES:-deb}" \
  -w /work \
  "$IMAGE" \
  bash -lc '
    set -euo pipefail
    cd /work
    npm install --package-lock=false --ignore-scripts >/dev/null
    cd /work/apps/desktop
    npx tauri build --features app-runtime --bundles "${TAURI_BUNDLES:-deb}"
    mkdir -p /artifacts
    if [ -d /tmp/target/release/bundle ]; then
      cp -a /tmp/target/release/bundle/. /artifacts/
    fi
    cp -a /tmp/target/release/mail-agent-desktop /artifacts/ 2>/dev/null || true
  '

echo "artifacts: $OUT"
find "$OUT" -maxdepth 3 -type f -printf '%P\n' | sed 's/^/  /'
