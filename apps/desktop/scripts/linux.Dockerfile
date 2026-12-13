# syntax=docker/dockerfile:1
# Linux desktop bundles (.deb + AppImage, x86-64). Ubuntu 22.04 = glibc 2.35, so the result
# runs on Ubuntu 22.04+ and Debian 12+. Run through scripts/build-linux.sh (docs/desktop.md).

FROM ubuntu:22.04 AS toolchain
ARG DEBIAN_FRONTEND=noninteractive
# Tauri's Linux prerequisites, plus libdbus-1-dev + pkg-config for the keyring (Secret Service).
RUN apt-get update && apt-get install -y --no-install-recommends \
      libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
      libayatana-appindicator3-dev librsvg2-dev patchelf libdbus-1-dev pkg-config ca-certificates \
 && rm -rf /var/lib/apt/lists/*
RUN curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
COPY --from=node:22-bookworm-slim /usr/local/bin/ /usr/local/bin/
COPY --from=node:22-bookworm-slim /usr/local/lib/node_modules/ /usr/local/lib/node_modules/
RUN corepack enable pnpm
ENV PATH=/root/.cargo/bin:$PATH \
    COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    CI=true \
    CARGO_BUILD_JOBS=2 \
    APPIMAGE_EXTRACT_AND_RUN=1

FROM toolchain AS build
# Parallel compile jobs: build-linux.sh passes KASNAK_LINUX_JOBS (default 6).
ARG JOBS=6
WORKDIR /src
COPY . .
# No updater signing key here: updater artifacts off (docs/desktop.md, Updates).
RUN --mount=type=cache,id=kasnak-linux-cargo,target=/root/.cargo/registry \
    --mount=type=cache,id=kasnak-linux-target,target=/src/target \
    --mount=type=cache,id=kasnak-linux-home-cache,target=/root/.cache \
    --mount=type=cache,id=kasnak-linux-pnpm,target=/root/.local/share/pnpm \
    export CARGO_BUILD_JOBS=$JOBS \
 && rm -rf target/release/bundle \
 && pnpm install --frozen-lockfile \
 && pnpm --filter @kasnak/desktop tauri build --bundles deb,appimage \
      --config '{"bundle":{"createUpdaterArtifacts":false}}' \
 && mkdir /out \
 && cp target/release/bundle/deb/*.deb target/release/bundle/appimage/*.AppImage /out/

FROM scratch
COPY --from=build /out/ /
