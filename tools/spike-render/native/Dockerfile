# Disposable toolchain for PLAN-platform R2.
# - Chromium for the "compare with Chrome" side
# - WebKitGTK 4.1 + Xvfb for the real Linux engine
# - Node for the shared capture/report scripts
#
# The host checkout is mounted at /work; nothing is installed on the host.
FROM debian:trixie-slim

ENV DEBIAN_FRONTEND=noninteractive
ENV WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
ENV WEBKIT_DISABLE_COMPOSITING_MODE=1
ENV GDK_SCALE=1
ENV PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1
ENV LIBGL_ALWAYS_SOFTWARE=1

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates \
      chromium \
      gir1.2-webkit2-4.1 \
      libwebkit2gtk-4.1-0 \
      nodejs \
      python3 \
      python3-gi \
      python3-gi-cairo \
      xauth \
      xvfb \
      fonts-dejavu-core \
      fonts-liberation \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /work
CMD ["bash"]
