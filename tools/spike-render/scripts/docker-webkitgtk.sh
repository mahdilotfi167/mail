#!/usr/bin/env bash
#
# Builds and runs the disposable R2 toolchain container.
# Installs nothing on the host. Artifacts stay in tools/spike-render/artifacts.
#
# Usage:
#   bash scripts/docker-webkitgtk.sh            # chromium + webkitgtk + report
#   SPIKE_SKIP_BUILD=1 bash scripts/docker-webkitgtk.sh
#   SPIKE_ONLY=webkitgtk bash scripts/docker-webkitgtk.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="spike-render-tools:trixie"
ONLY="${SPIKE_ONLY:-all}"

if [[ "${SPIKE_SKIP_BUILD:-0}" != "1" ]]; then
  docker build -t "$IMAGE" "$ROOT/native"
fi

docker run --rm \
  --shm-size=1g \
  -e WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 \
  -e WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  -e GDK_SCALE=1 \
  -e PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1 \
  -e LIBGL_ALWAYS_SOFTWARE=1 \
  -e SPIKE_ONLY="$ONLY" \
  -v "$ROOT:/work" \
  -w /work \
  "$IMAGE" \
  bash -lc '
    set -euo pipefail
    ONLY="${SPIKE_ONLY:-all}"
    node scripts/generate-fixtures.mjs
    node scripts/make-jobs.mjs
    node scripts/serve.mjs 8765 >/tmp/http.log 2>&1 &
    SERVER=$!
    trap "kill $SERVER 2>/dev/null || true" EXIT
    sleep 1
    if [ "$ONLY" = "all" ] || [ "$ONLY" = "chromium" ]; then
      CHROMIUM_EXECUTABLE=/usr/bin/chromium node scripts/compare.mjs --engines=chromium
    fi
    if [ "$ONLY" = "all" ] || [ "$ONLY" = "webkitgtk" ]; then
      xvfb-run -a -s "-screen 0 1920x1080x24" \
        python3 scripts/webkitgtk-snapshot.py artifacts/jobs.json
    fi
    node scripts/report.mjs
  '

echo "artifacts: $ROOT/artifacts"
echo "report:    $ROOT/artifacts/report.md"
