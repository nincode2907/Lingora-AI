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
# Mẫu ngữ pháp theo cấp JLPT: OpenJLPT (CC BY-SA 4.0), 5 tệp ghim commit và sha256 (bắt buộc, sai mã
# thì build dừng). scripts/merge-grammar.sh gộp thành grammar/grammar.csv.
ARG OPENJLPT_COMMIT=0d1d3410bec90bd4098a7c72de820543cb4f707c
ARG OPENJLPT_SHA256_N5=3037599cf68aae422ea1d644f84ed129984a37b2a61851ca5f9535a1f4aa7e7e
ARG OPENJLPT_SHA256_N4=7c02c65a2f0730163b4224fec7aaf180f91c0e826104bd47593c06ad20eeba32
ARG OPENJLPT_SHA256_N3=80e167892371136a85eb9eb8ad7c3a302f09ce53cf0cd8cf924c591684109dc3
ARG OPENJLPT_SHA256_N2=d0a595bd1c91c78b8976f4013e2b765d0c47082fadcf95ab127fafc2b9187fe4
ARG OPENJLPT_SHA256_N1=edfe4933ca425c229b480b09b0380c1b07fcff8495aef69b5083ec88a077ba86
COPY scripts/fetch-sources.sh scripts/merge-grammar.sh /usr/local/bin/
RUN sh /usr/local/bin/fetch-sources.sh /sources

# --- 2. Giao diện (Svelte + Vite) ---------------------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY assets/brand /src/assets/brand
COPY server/science /src/server/science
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
