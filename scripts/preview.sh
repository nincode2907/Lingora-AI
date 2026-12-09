#!/bin/sh
# Bản xem thử của cây mã này (cho My Lab chụp màn, hoặc chạy tay): máy chủ chạy bằng `cargo run` trong
# container Rust, giao diện chạy bằng `vite dev`. Không đụng data/ thật, không dùng cổng 16200/16201.
#
# Biến môi trường (đều có mặc định):
#   PREVIEW_PORT      cổng giao diện (mặc định 16280, trong khối 16200–16299)
#   PREVIEW_API_PORT  cổng máy chủ (mặc định PREVIEW_PORT + 1)
#   PREVIEW_DATA_DIR  thư mục dữ liệu riêng của bản xem thử (mặc định /tmp/lingora-preview-<cổng>)
#   PREVIEW_SEED_DB   CSDL chép làm dữ liệu ban đầu khi thư mục trên chưa có lingora.db
#                     (mặc định data/lingora.db của repo chính; chép bằng `sqlite3 .backup`, an toàn khi app thật đang chạy)
#
# Chạy tới khi bị dừng (Ctrl+C hoặc SIGTERM), lúc đó tắt cả container lẫn vite.
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
PORT=${PREVIEW_PORT:-16280}
API=${PREVIEW_API_PORT:-$((PORT + 1))}
DATA=${PREVIEW_DATA_DIR:-/tmp/lingora-preview-$PORT}
MAIN=$(git -C "$ROOT" worktree list --porcelain | sed -n '1s/^worktree //p')
SEED=${PREVIEW_SEED_DB:-$MAIN/data/lingora.db}
NAME="lingora-preview-$PORT"

case "$DATA" in
  "$MAIN/data"|"$MAIN/data/") echo "PREVIEW_DATA_DIR không được là data/ thật" >&2; exit 2 ;;
esac

mkdir -p "$DATA"
if [ ! -f "$DATA/lingora.db" ] && [ -f "$SEED" ]; then
  echo "chép dữ liệu từ $SEED"
  sqlite3 "$SEED" ".backup '$DATA/lingora.db'"
fi

VITE=""
cleanup() {
  [ -n "$VITE" ] && kill "$VITE" 2>/dev/null || true
  docker rm -f "$NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' INT TERM

docker rm -f "$NAME" >/dev/null 2>&1 || true
docker run -d --name "$NAME" \
  -p "127.0.0.1:$API:$API" \
  -v "$ROOT/server":/src:ro \
  -v /tmp/lingora-cargo-home:/usr/local/cargo/registry \
  -v /tmp/lingora-target:/target -e CARGO_TARGET_DIR=/target \
  -v "$DATA":/data -e DATA_DIR=/data \
  -e APP_PORT="$API" -e BIND_ADDR=0.0.0.0 -e WEB_DIR=/nonexistent \
  -e TZ="${TZ:-Asia/Ho_Chi_Minh}" \
  -w /src rust:1-bookworm cargo run --locked >/dev/null

echo "đang biên dịch và mở máy chủ ở cổng $API (lần đầu có thể mất vài phút)"
until curl -sf "http://127.0.0.1:$API/api/health" >/dev/null 2>&1; do
  if [ -z "$(docker ps -q --filter "name=^$NAME\$")" ]; then
    echo "máy chủ dừng trước khi sẵn sàng:" >&2
    docker logs --tail 40 "$NAME" >&2 2>&1 || true
    exit 3
  fi
  sleep 2
done
echo "máy chủ sẵn sàng"

cd "$ROOT/web"
[ -d node_modules ] || npm ci --no-audit --no-fund
LINGORA_API_PORT="$API" npx vite --host 127.0.0.1 --port "$PORT" --strictPort &
VITE=$!
wait "$VITE"
