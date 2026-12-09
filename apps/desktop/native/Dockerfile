# Disposable Linux packaging toolchain for the Tauri shell.
#
# Builds deb/AppImage in a container so the host needs no system packages.
# The checkout is mounted at /work; cargo output goes to /tmp/target inside the
# container (never into the host's already-full root target).
FROM debian:trixie-slim

ENV DEBIAN_FRONTEND=noninteractive
ENV CARGO_TARGET_DIR=/tmp/target
ENV CARGO_INCREMENTAL=0
ENV RUST_BACKTRACE=1

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates curl build-essential pkg-config git \
      nodejs npm \
      libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev libssl-dev libsoup-3.0-dev \
      xvfb dbus-x11 dbus gnome-keyring \
      desktop-file-utils file \
 && rm -rf /var/lib/apt/lists/*

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain stable
ENV PATH="/root/.cargo/bin:${PATH}"

WORKDIR /work
