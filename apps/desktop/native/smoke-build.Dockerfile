# Lightweight native build+smoke image.
# Uses the Node base so npm/node are present without Debian's npm dependency tree;
# host node_modules from the checkout are reused (this image does not run npm install).
FROM node:22-trixie-slim

ENV DEBIAN_FRONTEND=noninteractive
ENV CARGO_TARGET_DIR=/tmp/target
ENV CARGO_PROFILE_DEV_DEBUG=0
ENV CARGO_INCREMENTAL=0
ENV WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
ENV WEBKIT_DISABLE_COMPOSITING_MODE=1
ENV LIBGL_ALWAYS_SOFTWARE=1

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential pkg-config ca-certificates curl git file \
      libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev libssl-dev libsoup-3.0-dev \
      xvfb dbus-x11 dbus gnome-keyring webkit2gtk-driver \
      desktop-file-utils \
  && rm -rf /var/lib/apt/lists/*

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain 1.99.1 \
        --component rustfmt --component clippy
ENV PATH="/root/.cargo/bin:${PATH}"

WORKDIR /work
