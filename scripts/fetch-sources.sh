#!/bin/sh
# Tải dữ liệu gốc của Lingora AI vào thư mục $1 (chạy ở tầng build của Docker).
#
# Kết quả (tên cố định, server/src/content/import.rs đọc các tên này):
#   jmdict-eng.json      JMdict tiếng Anh, bản đầy đủ (jmdict-simplified)
#   kanjidic2-en.json    KANJIDIC2 (jmdict-simplified)
#   kradfile.json        KRADFILE (jmdict-simplified)
#   jlpt/n5.csv … n1.csv danh sách từ JLPT của cộng đồng
#   unihan/*.txt         Unihan (chỉ dùng trường kVietnamese)
#   VERSIONS.txt         URL và phiên bản đã tải; đổi nội dung tệp này thì app nạp lại khi khởi động
#
# Biến môi trường (đều là ARG trong Dockerfile):
#   JMDICT_SIMPLIFIED_TAG  tag bản phát hành của jmdict-simplified; để trống thì lấy bản mới nhất
#   JLPT_BASE_URL          thư mục chứa n5.csv … n1.csv
#   UNIHAN_URL             địa chỉ Unihan.zip
set -eu

OUT="${1:?cần thư mục đích}"
JMDICT_SIMPLIFIED_TAG="${JMDICT_SIMPLIFIED_TAG:-}"
JLPT_BASE_URL="${JLPT_BASE_URL:-https://raw.githubusercontent.com/stephenmk/yomitan-jlpt-vocab/main/original_data}"
UNIHAN_URL="${UNIHAN_URL:-https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip}"

mkdir -p "$OUT/jlpt" "$OUT/unihan"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
VERSIONS="$OUT/VERSIONS.txt"
: > "$VERSIONS"

# --- jmdict-simplified: JMdict, KANJIDIC2, KRADFILE -------------------------------------------
API="https://api.github.com/repos/scriptin/jmdict-simplified/releases"
if [ -n "$JMDICT_SIMPLIFIED_TAG" ]; then
  curl -fsSL "$API/tags/$JMDICT_SIMPLIFIED_TAG" -o "$TMP/release.json"
else
  curl -fsSL "$API/latest" -o "$TMP/release.json"
fi
TAG="$(grep -o '"tag_name": *"[^"]*"' "$TMP/release.json" | head -n 1 | sed 's/.*"\([^"]*\)"$/\1/')"
grep -o '"browser_download_url": *"[^"]*"' "$TMP/release.json" | sed 's/.*"\([^"]*\)"$/\1/' > "$TMP/urls.txt"
echo "jmdict-simplified: $TAG" >> "$VERSIONS"

# $1: tiền tố tên asset (jmdict-eng, kanjidic2-en, kradfile); $2: tên tệp JSON đích.
fetch_json() {
  url="$(grep -E "/$1-[0-9][^/]*\.json\.zip$" "$TMP/urls.txt" | head -n 1 || true)"
  if [ -z "$url" ]; then
    url="$(grep -E "/$1-[0-9][^/]*\.json\.tgz$" "$TMP/urls.txt" | head -n 1 || true)"
  fi
  if [ -z "$url" ]; then
    echo "Không thấy asset $1 trong bản $TAG của jmdict-simplified" >&2
    exit 1
  fi
  echo "  tải $url"
  case "$url" in
    *.zip)
      curl -fsSL "$url" -o "$TMP/$2.zip"
      unzip -p "$TMP/$2.zip" '*.json' > "$OUT/$2"
      ;;
    *.tgz)
      curl -fsSL "$url" -o "$TMP/$2.tgz"
      tar -xzOf "$TMP/$2.tgz" > "$OUT/$2"
      ;;
  esac
  [ -s "$OUT/$2" ] || { echo "Tệp $2 rỗng sau khi giải nén" >&2; exit 1; }
  echo "$2: $url" >> "$VERSIONS"
}

fetch_json jmdict-eng jmdict-eng.json
fetch_json kanjidic2-en kanjidic2-en.json
fetch_json kradfile kradfile.json

# --- Danh sách JLPT ------------------------------------------------------------------------------
for level in 5 4 3 2 1; do
  echo "  tải $JLPT_BASE_URL/n$level.csv"
  curl -fsSL "$JLPT_BASE_URL/n$level.csv" -o "$OUT/jlpt/n$level.csv"
done
echo "jlpt: $JLPT_BASE_URL" >> "$VERSIONS"

# --- Unihan --------------------------------------------------------------------------------------
echo "  tải $UNIHAN_URL"
curl -fsSL "$UNIHAN_URL" -o "$TMP/Unihan.zip"
unzip -o -q "$TMP/Unihan.zip" '*.txt' -d "$OUT/unihan"
echo "unihan: $UNIHAN_URL" >> "$VERSIONS"

echo "Đã tải dữ liệu gốc vào $OUT:"
cat "$VERSIONS"
