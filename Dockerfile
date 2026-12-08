# syntax=docker/dockerfile:1
# Lingora AI: một container phục vụ cả API lẫn giao diện đã build.
# Bốn tầng: tải dữ liệu gốc → build giao diện → build máy chủ → ảnh chạy.

# --- 1. Dữ liệu gốc (JMdict, KANJIDIC2, KRADFILE, danh sách JLPT, Unihan) -------------------------
FROM debian:bookworm-slim AS sources
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl unzip \
 && rm -rf /var/lib/apt/lists/*
# Ghim bản jmdict-simplified bằng --build-arg JMDICT_SIMPLIFIED_TAG=<tag>; để trống là lấy bản mới nhất
# (tag thật được ghi vào VERSIONS.txt và hiện ở trang «Nguồn dữ liệu»).
ARG JMDICT_SIMPLIFIED_TAG=
ARG JLPT_BASE_URL=https://raw.githubusercontent.com/stephenmk/yomitan-jlpt-vocab/main/original_data
ARG UNIHAN_URL=https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip
COPY scripts/fetch-sources.sh /usr/local/bin/fetch-sources.sh
RUN sh /usr/local/bin/fetch-sources.sh /sources

# --- 2. Giao diện (Svelte + Vite) ---------------------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json* ./
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi
COPY assets/brand /src/assets/brand
COPY web/ ./
RUN npm run build

# --- 3. Máy chủ (Rust) --------------------------------------------------------------------------
FROM rust:1-bookworm AS server
WORKDIR /src/server
# Build phụ thuộc trước với mã giả để tận dụng cache của Docker.
COPY server/Cargo.toml server/Cargo.lock* ./
RUN mkdir -p src \
 && echo 'fn main() {}' > src/main.rs \
 && touch src/lib.rs \
 && cargo build --release \
 && rm -rf src
COPY server/ ./
RUN touch src/main.rs src/lib.rs && cargo build --release

# --- 4. Ảnh chạy --------------------------------------------------------------------------------
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=sources /sources /app/sources
COPY --from=web /src/web/dist /app/web
COPY --from=server /src/server/target/release/lingora-server /usr/local/bin/lingora-server
ENV BIND_ADDR=0.0.0.0 \
    APP_PORT=16200 \
    DATA_DIR=/data \
    SOURCES_DIR=/app/sources \
    WEB_DIR=/app/web
EXPOSE 16200
CMD ["lingora-server"]
