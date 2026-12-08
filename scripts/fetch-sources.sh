#!/bin/sh
# Tải dữ liệu gốc của Lingora AI vào thư mục $1 (chạy ở tầng build của Docker).
#
# Kết quả (tên cố định, server/src/content/import.rs đọc các tên này):
#   jmdict-eng.json      JMdict tiếng Anh, bản đầy đủ (jmdict-simplified)
#   kanjidic2-all.json   KANJIDIC2 đủ mọi chữ (jmdict-simplified, bản «all»; app chỉ lấy nghĩa tiếng Anh)
#   kradfile.json        KRADFILE (jmdict-simplified)
#   jlpt/n5.csv … n1.csv danh sách từ JLPT của cộng đồng
#   unihan/*.txt         Unihan (chỉ dùng trường kVietnamese)
#   VERSIONS.txt         phiên bản đã ghim và SHA-256 của từng tệp; đổi nội dung tệp này thì app nạp lại
#
# Tải vào một thư mục tạm cạnh $1, kiểm từng tệp, ghi dấu SHA-256, rồi mới thay $1 bằng thư mục
# đó. Bị ngắt (mất mạng, Ctrl-C) ở bất kỳ bước nào trước đó thì $1 còn nguyên bộ cũ. Máy chủ đối
# chiếu lại SHA-256 trước khi nạp, nên bộ nguồn lẫn tệp hay tải dở cũng không vào được kho.
#
# Mọi nguồn đều ghim phiên bản (biến môi trường, đều là ARG trong Dockerfile; không cho để trống):
#   JMDICT_SIMPLIFIED_TAG  tag bản phát hành của jmdict-simplified, ví dụ 3.6.2+20261201004531
#   JLPT_REPO              repo GitHub chứa danh sách JLPT (owner/name)
#   JLPT_COMMIT            mã commit đầy đủ của repo đó
#   UNIHAN_URL             địa chỉ Unihan.zip có số phiên bản Unicode trong đường dẫn
set -eu

OUT="${1:?cần thư mục đích}"
JMDICT_SIMPLIFIED_TAG="${JMDICT_SIMPLIFIED_TAG:-3.6.2+20261201004531}"
JLPT_REPO="${JLPT_REPO:-stephenmk/yomitan-jlpt-vocab}"
JLPT_COMMIT="${JLPT_COMMIT:-b062d4e38c4bdd0950ae1d4ec55f04b176182e03}"
UNIHAN_URL="${UNIHAN_URL:-https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip}"

[ -n "$JMDICT_SIMPLIFIED_TAG" ] || { echo "JMDICT_SIMPLIFIED_TAG không được để trống" >&2; exit 1; }
case "$JLPT_COMMIT" in
  *[!0-9a-f]* | "") echo "JLPT_COMMIT phải là mã commit (hex), không phải tên nhánh: $JLPT_COMMIT" >&2; exit 1 ;;
esac
[ "${#JLPT_COMMIT}" -eq 40 ] || { echo "JLPT_COMMIT phải đủ 40 ký tự: $JLPT_COMMIT" >&2; exit 1; }

OUT="${OUT%/}"
PARENT="$(dirname "$OUT")"
mkdir -p "$PARENT"
TMP="$(mktemp -d)"
STAGE="$(mktemp -d "$PARENT/.sources-new.XXXXXX")"
trap 'rm -rf "$TMP" "$STAGE"' EXIT
# mktemp tạo thư mục quyền 700; bộ nguồn công bố ra phải đọc được như thư mục thường.
chmod 755 "$STAGE"
mkdir -p "$STAGE/jlpt" "$STAGE/unihan"
VERSIONS="$STAGE/VERSIONS.txt"
: > "$VERSIONS"

fail() { echo "$*" >&2; exit 1; }

# sha256sum (Linux) hoặc shasum -a 256 (macOS); cùng khuôn «<hex>  <tệp>».
if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$@"; }
else
  sha256() { shasum -a 256 "$@"; }
fi

# --- jmdict-simplified: JMdict, KANJIDIC2, KRADFILE -------------------------------------------
# Tag có dấu «+», trong đường dẫn phải mã hoá thành %2B.
TAG_URL="$(printf '%s' "$JMDICT_SIMPLIFIED_TAG" | sed 's/+/%2B/g')"
BASE="https://github.com/scriptin/jmdict-simplified/releases/download/$TAG_URL"
echo "jmdict-simplified: $JMDICT_SIMPLIFIED_TAG" >> "$VERSIONS"

# $1: tiền tố tên asset (jmdict-eng, kanjidic2-all, kradfile); $2: tên tệp JSON đích.
fetch_json() {
  url="$BASE/$1-$TAG_URL.json.zip"
  echo "  tải $url"
  curl -fsSL "$url" -o "$TMP/$2.zip"
  unzip -p "$TMP/$2.zip" '*.json' > "$STAGE/$2"
  [ -s "$STAGE/$2" ] || fail "Tệp $2 rỗng sau khi giải nén"
  # JSON bị cắt dở thì không kết thúc bằng «}».
  last="$(tail -c 64 "$STAGE/$2" | tr -d ' \t\r\n' | tail -c 1)"
  [ "$last" = "}" ] || fail "Tệp $2 không kết thúc bằng «}» (giải nén dở?)"
}

fetch_json jmdict-eng jmdict-eng.json
fetch_json kanjidic2-all kanjidic2-all.json
fetch_json kradfile kradfile.json

# --- Danh sách JLPT ------------------------------------------------------------------------------
JLPT_BASE="https://raw.githubusercontent.com/$JLPT_REPO/$JLPT_COMMIT/original_data"
for level in 5 4 3 2 1; do
  f="$STAGE/jlpt/n$level.csv"
  echo "  tải $JLPT_BASE/n$level.csv"
  curl -fsSL "$JLPT_BASE/n$level.csv" -o "$f"
  # Ngoài dòng tiêu đề phải có dòng từ.
  [ "$(grep -c . "$f")" -ge 2 ] || fail "Danh sách n$level.csv không có dòng từ nào"
done
echo "jlpt: $JLPT_REPO@$JLPT_COMMIT" >> "$VERSIONS"

# --- Unihan --------------------------------------------------------------------------------------
echo "  tải $UNIHAN_URL"
curl -fsSL "$UNIHAN_URL" -o "$TMP/Unihan.zip"
unzip -o -q "$TMP/Unihan.zip" '*.txt' -d "$STAGE/unihan"
grep -q 'kVietnamese' "$STAGE"/unihan/*.txt || fail "Unihan không có dòng kVietnamese nào"
echo "unihan: $UNIHAN_URL" >> "$VERSIONS"

# --- Dấu vân tay nội dung ------------------------------------------------------------------------
# Nội dung tại cùng một địa chỉ có đổi thì VERSIONS.txt cũng đổi, app sẽ nạp lại. Máy chủ tính lại
# các dấu này trước khi nạp (server/src/content/import.rs, verify_fingerprints).
(
  cd "$STAGE"
  find . -type f ! -name VERSIONS.txt | LC_ALL=C sort | while read -r f; do
    sha256 "$f"
  done
) | sed 's/^/sha256: /' >> "$VERSIONS"
count="$(grep -c '^sha256: ' "$VERSIONS")"
[ "$count" -ge 9 ] || fail "Chỉ có $count dấu SHA-256, thiếu tệp"

# --- Công bố: thay $OUT bằng bộ vừa tải -----------------------------------------------------------
# Hai lần đổi tên trong cùng thư mục cha; giữa hai lần đó $OUT tạm vắng (máy chủ khởi động lúc ấy
# chỉ chạy với kho hiện có, không nạp).
OLD=""
if [ -e "$OUT" ]; then
  OLD="$PARENT/.sources-old.$$"
  mv "$OUT" "$OLD"
fi
mv "$STAGE" "$OUT"
[ -z "$OLD" ] || rm -rf "$OLD"

echo "Đã tải dữ liệu gốc vào $OUT:"
cat "$OUT/VERSIONS.txt"
