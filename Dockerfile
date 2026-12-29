# syntax=docker/dockerfile:1.7
# Builds the WASM components + browser microapps, then serves dist/web with nginx.
#
#   docker build -t toolkit-web .
#   docker run --rm -p 8080:8080 toolkit-web      → http://localhost:8080/

ARG NODE_VERSION=24
ARG NGINX_IMAGE=nginxinc/nginx-unprivileged:1.31-alpine

# ---------------------------------------------------------------------------
# Build stage: Rust (via rust-toolchain.toml) + wasm-tools + Node/pnpm + Jco
# ---------------------------------------------------------------------------
# The output (WASM + JS) is platform-independent: build once, natively, on the
# builder's platform even for multi-arch images (no QEMU emulation of the Rust build).
FROM --platform=$BUILDPLATFORM node:${NODE_VERSION}-bookworm AS build
ARG WASM_TOOLS_VERSION=1.264.0
ARG BUILDARCH
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH \
    COREPACK_ENABLE_DOWNLOAD_PROMPT=0

# rustup only; the toolchain and wasm32 target come from rust-toolchain.toml below.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain none

# Pinned prebuilt wasm-tools (much faster than cargo install).
RUN case "$BUILDARCH" in \
      amd64) arch=x86_64 ;; arm64) arch=aarch64 ;; \
      *) echo "Unsupported BUILDARCH: $BUILDARCH" >&2; exit 1 ;; \
    esac \
 && name="wasm-tools-${WASM_TOOLS_VERSION}-${arch}-linux" \
 && curl -fsSL "https://github.com/bytecodealliance/wasm-tools/releases/download/v${WASM_TOOLS_VERSION}/${name}.tar.gz" \
      | tar -xz -C /usr/local/bin --strip-components=1 "${name}/wasm-tools" \
 && wasm-tools --version

WORKDIR /src

COPY rust-toolchain.toml ./
RUN cargo --version && rustup target list --installed

COPY package.json pnpm-lock.yaml ./
# Corepack installs the pnpm version pinned in package.json "packageManager".
RUN corepack enable \
 && pnpm install --frozen-lockfile

COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY hosts hosts
COPY scripts scripts
COPY apps apps

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    pnpm run build \
 && test -f dist/web/index.html \
 && node --input-type=module -e '\
      import { MODULES } from "./apps/sdk/catalog.js"; import { existsSync } from "node:fs"; \
      const missing = Object.entries(MODULES).filter(([, m]) => m.status === "stable") \
        .filter(([n, m]) => !existsSync("dist/web/modules/" + n + "/" + m.version + "/" + n + ".js")).map(([n]) => n); \
      if (missing.length) { console.error("missing modules: " + missing); process.exit(1); }' 

# ---------------------------------------------------------------------------
# Runtime stage: static files only, nginx as non-root on port 8080
# ---------------------------------------------------------------------------
FROM ${NGINX_IMAGE}
USER root
RUN rm -rf /usr/share/nginx/html/*
COPY docker/nginx.conf /etc/nginx/conf.d/default.conf
COPY docker/security-headers.conf /etc/nginx/snippets/security-headers.conf
COPY --from=build /src/dist/web /usr/share/nginx/html
USER 101
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD wget -q -O /dev/null http://127.0.0.1:8080/healthz || exit 1
