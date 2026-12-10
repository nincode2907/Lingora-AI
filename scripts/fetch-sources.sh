#!/bin/sh
# Tải dữ liệu gốc của Lingora AI vào thư mục $1 (chạy ở tầng build của Docker).
#
# Kết quả (tên cố định, server/src/content/import.rs đọc các tên này):
#   jmdict-eng.json      JMdict tiếng Anh, bản đầy đủ (jmdict-simplified)
#   kanjidic2-all.json   KANJIDIC2 đủ mọi chữ (jmdict-simplified, bản «all»; app chỉ lấy nghĩa tiếng Anh)
#   kradfile.json        KRADFILE (jmdict-simplified)
#   jlpt/n5.csv … n1.csv danh sách từ JLPT của cộng đồng
#   unihan/*.txt         Unihan (chỉ dùng trường kVietnamese)
#   grammar/grammar.csv  danh sách mẫu ngữ pháp theo cấp JLPT: 5 tệp OpenJLPT gộp bằng scripts/merge-grammar.sh
#   VERSIONS.txt         phiên bản đã ghim của từng nguồn; đổi nội dung tệp này thì app nạp lại
#
# Tải vào một thư mục tạm cạnh $1, kiểm từng tệp, rồi mới thay $1 bằng thư mục đó. Bị ngắt (mất
# mạng, Ctrl-C) trước bước thay thì $1 còn nguyên bộ cũ.
#
# Mọi nguồn đều ghim phiên bản (biến môi trường, đều là ARG trong Dockerfile; không cho để trống):
#   JMDICT_SIMPLIFIED_TAG  tag bản phát hành của jmdict-simplified, ví dụ 3.6.2+20261201004531
#   JLPT_REPO              repo GitHub chứa danh sách JLPT (owner/name)
#   JLPT_COMMIT            mã commit đầy đủ của repo đó
#   UNIHAN_URL             địa chỉ Unihan.zip có số phiên bản Unicode trong đường dẫn
#   OPENJLPT_COMMIT        mã commit đầy đủ của repo evanclan/OpenJLPT (mẫu ngữ pháp, CC BY-SA 4.0)
#   OPENJLPT_SHA256_N5 … N1  mã sha256 của từng tệp data/csv/grammar-nX.csv ở commit đó; tệp sai mã thì dừng
#
# Cần scripts/merge-grammar.sh nằm cạnh tệp này (Dockerfile chép cả hai).
set -eu

OUT="${1:?cần thư mục đích}"
JMDICT_SIMPLIFIED_TAG="${JMDICT_SIMPLIFIED_TAG:-3.6.2+20261201004531}"
JLPT_REPO="${JLPT_REPO:-stephenmk/yomitan-jlpt-vocab}"
JLPT_COMMIT="${JLPT_COMMIT:-b062d4e38c4bdd0950ae1d4ec55f04b176182e03}"
UNIHAN_URL="${UNIHAN_URL:-https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip}"
OPENJLPT_COMMIT="${OPENJLPT_COMMIT:-0d1d3410bec90bd4098a7c72de820543cb4f707c}"
OPENJLPT_SHA256_N5="${OPENJLPT_SHA256_N5:-3037599cf68aae422ea1d644f84ed129984a37b2a61851ca5f9535a1f4aa7e7e}"
OPENJLPT_SHA256_N4="${OPENJLPT_SHA256_N4:-7c02c65a2f0730163b4224fec7aaf180f91c0e826104bd47593c06ad20eeba32}"
OPENJLPT_SHA256_N3="${OPENJLPT_SHA256_N3:-80e167892371136a85eb9eb8ad7c3a302f09ce53cf0cd8cf924c591684109dc3}"
OPENJLPT_SHA256_N2="${OPENJLPT_SHA256_N2:-d0a595bd1c91c78b8976f4013e2b765d0c47082fadcf95ab127fafc2b9187fe4}"
OPENJLPT_SHA256_N1="${OPENJLPT_SHA256_N1:-edfe4933ca425c229b480b09b0380c1b07fcff8495aef69b5083ec88a077ba86}"
HERE="$(cd "$(dirname "$0")" && pwd)"

[ -n "$JMDICT_SIMPLIFIED_TAG" ] || { echo "JMDICT_SIMPLIFIED_TAG không được để trống" >&2; exit 1; }
case "$JLPT_COMMIT" in
  *[!0-9a-f]* | "") echo "JLPT_COMMIT phải là mã commit (hex), không phải tên nhánh: $JLPT_COMMIT" >&2; exit 1 ;;
esac
[ "${#JLPT_COMMIT}" -eq 40 ] || { echo "JLPT_COMMIT phải đủ 40 ký tự: $JLPT_COMMIT" >&2; exit 1; }
case "$OPENJLPT_COMMIT" in
  *[!0-9a-f]* | "") echo "OPENJLPT_COMMIT phải là mã commit (hex), không phải tên nhánh: $OPENJLPT_COMMIT" >&2; exit 1 ;;
esac
[ "${#OPENJLPT_COMMIT}" -eq 40 ] || { echo "OPENJLPT_COMMIT phải đủ 40 ký tự: $OPENJLPT_COMMIT" >&2; exit 1; }
for v in "$OPENJLPT_SHA256_N5" "$OPENJLPT_SHA256_N4" "$OPENJLPT_SHA256_N3" "$OPENJLPT_SHA256_N2" "$OPENJLPT_SHA256_N1"; do
  case "$v" in
    *[!0-9a-f]* | "") echo "OPENJLPT_SHA256_N* phải là mã sha256 (64 ký tự hex): $v" >&2; exit 1 ;;
  esac
  [ "${#v}" -eq 64 ] || { echo "OPENJLPT_SHA256_N* phải đủ 64 ký tự: $v" >&2; exit 1; }
done
[ -f "$HERE/merge-grammar.sh" ] || { echo "Thiếu $HERE/merge-grammar.sh" >&2; exit 1; }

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

# sha256 của tệp $1: sha256sum (Linux, Docker), dự phòng shasum (macOS).
sha256_of() {
  if command -v sha256sum > /dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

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

# --- Mẫu ngữ pháp: OpenJLPT (CC BY-SA 4.0), 5 tệp ghim commit và sha256 ------------------------------
# AI không được bịa danh sách mẫu hay cấp độ nên đây là nguồn bắt buộc: thiếu hay sai mã là dừng.
OPENJLPT_BASE="https://raw.githubusercontent.com/evanclan/OpenJLPT/$OPENJLPT_COMMIT/data/csv"
mkdir -p "$STAGE/grammar" "$TMP/openjlpt"
for level in 5 4 3 2 1; do
  f="$TMP/openjlpt/grammar-n$level.csv"
  eval "want=\$OPENJLPT_SHA256_N$level"
  echo "  tải $OPENJLPT_BASE/grammar-n$level.csv"
  curl -fsSL "$OPENJLPT_BASE/grammar-n$level.csv" -o "$f"
  [ -s "$f" ] || fail "grammar-n$level.csv rỗng"
  got="$(sha256_of "$f")"
  [ "$got" = "$want" ] || fail "grammar-n$level.csv sai mã sha256 (có $got, cần $want)"
done
sh "$HERE/merge-grammar.sh" "$TMP/openjlpt" "$STAGE/grammar/grammar.csv"
echo "grammar: evanclan/OpenJLPT@$OPENJLPT_COMMIT" >> "$VERSIONS"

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
