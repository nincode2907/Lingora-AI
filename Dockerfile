# syntax=docker/dockerfile:1
# Lingora AI: một container phục vụ cả API lẫn giao diện đã build.
# Bốn tầng: tải dữ liệu gốc → build giao diện → build máy chủ → ảnh chạy.

# --- 1. Dữ liệu gốc (JMdict, KANJIDIC2, KRADFILE, danh sách JLPT, Unihan) -------------------------
FROM debian:bookworm-slim AS sources
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl unzip \
 && rm -rf /var/lib/apt/lists/*
# Mọi nguồn đều ghim phiên bản; muốn đổi thì sửa ở đây (và ghi lại trong README). Tag và commit được
# ghi vào VERSIONS.txt, hiện ở trang «Nguồn dữ liệu» và trong báo cáo nạp.
ARG JMDICT_SIMPLIFIED_TAG=3.6.2+20261201004531
ARG JLPT_REPO=stephenmk/yomitan-jlpt-vocab
ARG JLPT_COMMIT=b062d4e38c4bdd0950ae1d4ec55f04b176182e03
ARG UNIHAN_URL=https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip
# Mẫu ngữ pháp theo cấp JLPT (tuỳ chọn; để trống thì chưa có mẫu để học). Địa chỉ phải ghim phiên bản;
# xem scripts/fetch-sources.sh về khuôn CSV.
ARG GRAMMAR_CSV_URL=
ARG GRAMMAR_CSV_SHA256=
COPY scripts/fetch-sources.sh /usr/local/bin/fetch-sources.sh
RUN sh /usr/local/bin/fetch-sources.sh /sources

# --- 2. Giao diện (Svelte + Vite) ---------------------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY assets/brand /src/assets/brand
COPY web/ ./
RUN npm run build

# --- 3. Máy chủ (Rust) --------------------------------------------------------------------------
FROM rust:1-bookworm AS server
WORKDIR /src/server
# Build phụ thuộc trước với mã giả để tận dụng cache của Docker.
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir -p src \
 && echo 'fn main() {}' > src/main.rs \
 && touch src/lib.rs \
 && cargo build --release --locked \
 && rm -rf src
COPY server/ ./
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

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
