# Entorno para construir los paquetes de Linux. Ubuntu 22.04: lo construido aquí funciona en esa versión y en las posteriores.
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl file libayatana-appindicator3-dev libgtk-3-dev librsvg2-dev libssl-dev \
    libwebkit2gtk-4.1-dev libxdo-dev patchelf pkg-config wget xdg-utils desktop-file-utils appstream lintian \
    tesseract-ocr tesseract-ocr-spa poppler-utils xvfb dbus-x11 imagemagick xdotool \
  && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && cargo install tauri-cli --version 2.13.1 --locked && chmod -R a+rwX /opt/cargo /opt/rustup
