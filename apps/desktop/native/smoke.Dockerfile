# Smoke image: extends the packaging toolchain with a real WebKitWebDriver and
# tauri-driver. The app binary is built once by package-linux.sh and reused.
FROM mail-agent-tauri-pack:trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends webkit2gtk-driver \
 && rm -rf /var/lib/apt/lists/*

RUN cargo install tauri-driver --locked --version 2.2.0
