#!/usr/bin/env bash
#
# Builds a debug Tauri binary and runs tools/desktop-smoke against it.
# Reuses the host's installed node_modules; the image needs no npm install.
#
# Usage: bash apps/desktop/scripts/native-build-smoke.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP="$ROOT/apps/desktop"
IMAGE="mail-agent-native-smoke:trixie"
OUT="$APP/dist-native"

# Docker's build layers and the Rust target share the host disk.
available_kib=$(df -Pk "$ROOT" | awk 'NR == 2 { print $4 }')
if (( available_kib < 8000000 )); then
  echo "Native smoke needs at least 8 million KiB free before starting." >&2
  exit 75
fi
if [[ "${1:-}" != --no-build-image ]]; then
  docker build -t "$IMAGE" -f "$APP/native/smoke-build.Dockerfile" "$APP/native"
fi
mkdir -p "$OUT"

docker run --rm \
  --cpus=1 --memory=3g --memory-swap=3g \
  -e CARGO_BUILD_JOBS=1 -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_INCREMENTAL=0 \
  -e REUSE_SMOKE_APP="${REUSE_SMOKE_APP:-0}" \
  -e SMOKE_APPROVAL_DECISION="${SMOKE_APPROVAL_DECISION:-deny}" \
  --shm-size=1g \
  -v "$ROOT:/work" \
  -v "$OUT:/artifacts" \
  -w /work \
  "$IMAGE" \
  bash -lc '
    set -euo pipefail
    # Stop this disposable container before build output fills the host disk.
    (
      while sleep 5; do
        free_kib=$(df -Pk /tmp | awk "NR == 2 { print \$4 }")
        if (( free_kib < 3000000 )); then
          echo "Native smoke stopped: less than 3 million KiB free." >&2
          kill -TERM 1
          exit 75
        fi
      done
    ) &
    watchdog=$!
    trap "kill $watchdog 2>/dev/null || true" EXIT
    cd /work/apps/desktop
    if [[ "$REUSE_SMOKE_APP" == 1 ]]; then
      test -x /artifacts/mail-agent-desktop
    else
      npx tauri build --debug --no-bundle --features app-runtime
      cp /tmp/target/debug/mail-agent-desktop /artifacts/mail-agent-desktop
    fi
    cd /work
    cargo build --locked -p mock-exchange
    cargo install tauri-driver --locked --version 2.2.0 >/tmp/tauri-driver-install.log 2>&1
    export DISPLAY=:99
    Xvfb :99 -nolisten tcp -screen 0 1500x940x24 >/tmp/xvfb.log 2>&1 &
    XVFB=$!
    trap "kill $watchdog $XVFB 2>/dev/null || true" EXIT
    eval "$(dbus-launch --sh-syntax)"
    echo -n "smoke" | gnome-keyring-daemon --unlock --components=secrets >/tmp/keyring.log 2>&1 || true
    node tools/desktop-smoke/run.mjs \
      --app /artifacts/mail-agent-desktop --mock-server /tmp/target/debug/mock-exchange --require-app --require-inbox --require-approval --approval-decision "$SMOKE_APPROVAL_DECISION" --verbose
  '

echo "artifact: $OUT/mail-agent-desktop"
ls -lh "$OUT/mail-agent-desktop"
file "$OUT/mail-agent-desktop"
