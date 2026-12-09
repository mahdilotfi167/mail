#!/usr/bin/env bash
#
# Native smoke path. Requires the packaging image (native/Dockerfile) and a
# Tauri build. It runs under Xvfb with a private D-Bus session and a temporary
# Secret Service so the runtime's keyring is available.
#
# This is intentionally a separate step: native smoke is coordinated with the
# lead/smoke agent because it needs the runtime's `connect_mock` path against
# `tools/mock-exchange --none` (default http://127.0.0.1:8080/EWS/Exchange.asmx).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
IMAGE="mail-agent-tauri-pack:trixie"
BIN="${1:-$ROOT/apps/desktop/dist-native/mail-agent-desktop}"

if [[ ! -x "$BIN" ]]; then
  echo "Build the native binary first: npm run package:linux (from apps/desktop)" >&2
  exit 1
fi

docker run --rm \
  --shm-size=1g \
  -v "$ROOT:/work" \
  -v "$(dirname "$BIN"):/bin-host:ro" \
  -e WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  -e LIBGL_ALWAYS_SOFTWARE=1 \
  -w /work \
  "$IMAGE" \
  bash -lc '
    set -euo pipefail
    export DISPLAY=:99
    Xvfb :99 -screen 0 1500x940x24 >/tmp/xvfb.log 2>&1 &
    XVFB=$!
    trap "kill $XVFB 2>/dev/null || true" EXIT
    eval "$(dbus-launch --sh-syntax)"
    mkdir -p /tmp/keyring
    echo -n "smoke" | gnome-keyring-daemon --unlock --components=secrets >/tmp/keyring.log 2>&1 || true
    code=0
    timeout 15 /bin-host/'"$(basename "$BIN")"' >/tmp/mail-agent.log 2>&1 || code=$?
    if [ "$code" -ne 0 ] && [ "$code" -ne 124 ]; then
      echo "Native app exited unexpectedly ($code):" >&2
      tail -80 /tmp/mail-agent.log >&2
      exit "$code"
    fi
    echo "Native app stayed up for the smoke window (exit $code)."
    echo "Next: run tools/mock-exchange --none and drive onboarding connect_mock with tauri-driver."
  '
