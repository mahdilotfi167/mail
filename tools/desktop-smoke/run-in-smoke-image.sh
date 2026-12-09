#!/usr/bin/env bash
#
# Run tools/desktop-smoke inside the desktop workstream's smoke image.
#
# The Tauri app is not built here unless it is missing (or --build is passed):
# apps/desktop/scripts/package-linux.sh owns the Docker packaging build and
# writes apps/desktop/dist-native/mail-agent-desktop. The smoke image is
# apps/desktop/native/smoke.Dockerfile, which extends that packaging image
# with WebKitWebDriver and tauri-driver.
#
# This mirrors apps/desktop/scripts/native-smoke.sh (Xvfb, private D-Bus,
# temporary gnome-keyring), then runs the real connect_mock/list harness.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP="$ROOT/apps/desktop/dist-native/mail-agent-desktop"
SMOKE_IMAGE="${SMOKE_IMAGE:-mail-agent-tauri-smoke:trixie}"
BUILD_APP=auto
BUILD_IMAGE=auto
TIMEOUT="${SMOKE_TIMEOUT:-60}"
APPROVAL_DECISION="${SMOKE_APPROVAL_DECISION:-deny}"
REQUIRE_APPROVAL="${SMOKE_REQUIRE_APPROVAL:-0}"
VERBOSE="${SMOKE_VERBOSE:-1}"

usage() {
  cat <<'EOF'
Usage: bash tools/desktop-smoke/run-in-smoke-image.sh [options]

Options:
  --app PATH                 Packaged app binary (default:
                             apps/desktop/dist-native/mail-agent-desktop).
  --image NAME               Smoke image tag (default: mail-agent-tauri-smoke:trixie).
  --build                    Rebuild the app with package-linux.sh even if present.
  --no-build                 Never build the app; fail if the binary is missing.
  --build-image              Rebuild the smoke image even if present.
  --timeout SECONDS          Harness timeout (default: 60).
  --approval-decision MODE   approve or deny (default: deny).
  --require-approval         Fail if no demo approval is pending.
  --verbose                  Stream driver/mock output (default on).
  -h, --help                 Show this help.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app) APP="$2"; shift 2 ;;
    --image) SMOKE_IMAGE="$2"; shift 2 ;;
    --build) BUILD_APP=always; shift ;;
    --no-build) BUILD_APP=never; shift ;;
    --build-image) BUILD_IMAGE=always; shift ;;
    --timeout) TIMEOUT="$2"; shift 2 ;;
    --approval-decision) APPROVAL_DECISION="$2"; shift 2 ;;
    --require-approval) REQUIRE_APPROVAL=1; shift ;;
    --verbose) VERBOSE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

case "$APPROVAL_DECISION" in
  approve|deny) ;;
  *) echo "--approval-decision must be approve or deny" >&2; exit 2 ;;
esac

if ! command -v docker >/dev/null 2>&1; then
  echo "Docker is required for the packaged native smoke." >&2
  exit 1
fi

if [[ "$BUILD_APP" == "always" || ( "$BUILD_APP" == "auto" && ! -x "$APP" ) ]]; then
  echo "building the app with apps/desktop/scripts/package-linux.sh"
  bash "$ROOT/apps/desktop/scripts/package-linux.sh"
fi

if [[ ! -x "$APP" ]]; then
  echo "app binary not found: $APP" >&2
  echo "run apps/desktop/scripts/package-linux.sh first, or pass --app" >&2
  exit 1
fi

if [[ "$BUILD_IMAGE" == "always" ]] || ! docker image inspect "$SMOKE_IMAGE" >/dev/null 2>&1; then
  if ! docker image inspect mail-agent-tauri-pack:trixie >/dev/null 2>&1; then
    echo "building packaging image mail-agent-tauri-pack:trixie"
    docker build -t mail-agent-tauri-pack:trixie "$ROOT/apps/desktop/native"
  fi
  echo "building smoke image $SMOKE_IMAGE"
  docker build \
    -t "$SMOKE_IMAGE" \
    -f "$ROOT/apps/desktop/native/smoke.Dockerfile" \
    "$ROOT/apps/desktop/native"
fi

APP_DIR="$(cd "$(dirname "$APP")" && pwd)"
APP_NAME="$(basename "$APP")"

echo "running native smoke for $APP"
docker run --rm \
  --shm-size=1g \
  -v "$ROOT:/work" \
  -v "$APP_DIR:/bin-host:ro" \
  -e "APP_NAME=$APP_NAME" \
  -e "SMOKE_TIMEOUT=$TIMEOUT" \
  -e "SMOKE_APPROVAL_DECISION=$APPROVAL_DECISION" \
  -e "SMOKE_REQUIRE_APPROVAL=$REQUIRE_APPROVAL" \
  -e "SMOKE_VERBOSE=$VERBOSE" \
  -e WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  -e LIBGL_ALWAYS_SOFTWARE=1 \
  -w /work \
  "$SMOKE_IMAGE" \
  bash -lc '
    set -euo pipefail
    export DISPLAY=:99
    Xvfb :99 -screen 0 1500x940x24 >/tmp/xvfb.log 2>&1 &
    XVFB=$!
    trap "kill $XVFB 2>/dev/null || true" EXIT

    eval "$(dbus-launch --sh-syntax)"
    mkdir -p /tmp/keyring
    printf smoke | gnome-keyring-daemon --unlock --components=secrets >/tmp/keyring.log 2>&1 || true

    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/target}"
    cd /work
    if [[ ! -x /tmp/target/debug/mock-exchange ]]; then
      echo "building mock-exchange inside the smoke image"
      cargo build --locked -p mock-exchange
    fi

    args=(
      --app "/bin-host/${APP_NAME}"
      --mock-server /tmp/target/debug/mock-exchange
      --require-app
      --require-mock
      --require-inbox
      --approval-decision "${SMOKE_APPROVAL_DECISION}"
      --timeout "${SMOKE_TIMEOUT}"
    )
    if [[ "${SMOKE_REQUIRE_APPROVAL}" == "1" ]]; then args+=(--require-approval); fi
    if [[ "${SMOKE_VERBOSE}" == "1" ]]; then args+=(--verbose); fi

    node tools/desktop-smoke/run.mjs "${args[@]}"
  '
