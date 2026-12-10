#!/bin/sh
# Gộp 5 tệp mẫu ngữ pháp OpenJLPT (grammar-n5.csv … grammar-n1.csv trong thư mục $1) thành một tệp CSV $2
# theo khuôn mà server/src/content/import_grammar.rs đọc.
#
# - Cột `meaning` đổi tên thành `meaning_en`; thêm cột cuối `source` = OpenJLPT. Các cột còn lại (id,
#   pattern, reading, romaji, level, formation, example_ja, example_en, tags, notes) giữ nguyên; bộ
#   nạp chỉ lấy cột nó biết, formation/notes/ví dụ làm trường gốc cho AI dựa vào khi soạn bài.
# - Thứ tự: n5 → n1, giữ thứ tự dòng trong từng tệp (là thứ tự học).
# - Gộp bằng cách nối dòng, không đọc lại CSV, nên chỉ chạy được khi mỗi bản ghi nằm trên đúng một
#   dòng. Dòng có số dấu «"» lẻ (ô trích dẫn xuống dòng hoặc sai khuôn) làm script dừng với lỗi, không
#   đoán. Khi đó cần bộ đọc CSV thật (python3, mlr, csvkit): ghi vào báo cáo cho sếp duyệt.
# - Tiêu đề của 5 tệp phải giống hệt nhau và có đủ cột pattern, level, meaning.
set -eu

IN="${1:?cần thư mục chứa grammar-n5.csv … grammar-n1.csv}"
OUT="${2:?cần đường dẫn tệp đầu ra}"
SOURCE_NAME="OpenJLPT"

fail() { echo "$*" >&2; exit 1; }

# Làm sạch một tệp ra stdout: bỏ BOM ở đầu, bỏ CR cuối dòng, bỏ dòng trống, đảm bảo xuống dòng cuối.
BOM="$(printf '\357\273\277')"
clean() {
  awk -v bom="$BOM" 'NR == 1 { sub("^" bom, "") } { sub(/\r$/, "") } NF { print }' "$1"
}

HEADER=""
for level in 5 4 3 2 1; do
  f="$IN/grammar-n$level.csv"
  [ -s "$f" ] || fail "Thiếu hoặc rỗng: $f"
  h="$(clean "$f" | head -n 1)"
  if [ -z "$HEADER" ]; then
    HEADER="$h"
  elif [ "$h" != "$HEADER" ]; then
    fail "Tiêu đề của grammar-n$level.csv khác grammar-n5.csv: «$h» ≠ «$HEADER»"
  fi
  [ "$(clean "$f" | wc -l)" -ge 2 ] || fail "grammar-n$level.csv không có dòng mẫu nào"
  # Mỗi bản ghi phải trọn trên một dòng: số dấu «"» chẵn.
  bad="$(clean "$f" | awk '{ n = gsub(/"/, "\"") } n % 2 { print NR; exit }')"
  [ -z "$bad" ] || fail "grammar-n$level.csv dòng $bad có số dấu «\"» lẻ (ô trích dẫn xuống dòng?); cần bộ đọc CSV, không gộp bằng shell được"
  # Mỗi dòng mẫu phải mang cấp của tệp (`,5,` hoặc `,N5,`); dòng ghi cấp khác thì dừng, không đoán.
  bad="$(clean "$f" | tail -n +2 | awk -v l="$level" '$0 !~ ("," "N?" l ",") { print NR + 1; exit }')"
  [ -z "$bad" ] || fail "grammar-n$level.csv dòng $bad không mang cấp N$level (tệp lẫn cấp?)"
done

# Tiêu đề: có đủ ba cột bắt buộc, `meaning` → `meaning_en`.
NEW_HEADER="$(printf '%s\n' "$HEADER" | awk -F, '
  { for (i = 1; i <= NF; i++) { c = $i; if (c == "pattern") p = 1; if (c == "level") l = 1
      if (c == "meaning") { m = 1; $i = "meaning_en" } if (c == "meaning_en") e = 1 } }
  END { if (!p || !l || !m || e) exit 1 }
  { print }' OFS=,)" || fail "Tiêu đề phải có cột pattern, level, meaning (và chưa có meaning_en): $HEADER"

TMP="$(mktemp "$(dirname "$OUT")/.grammar-merge.XXXXXX")"
trap 'rm -f "$TMP"' EXIT
printf '%s,source\n' "$NEW_HEADER" > "$TMP"
for level in 5 4 3 2 1; do
  clean "$IN/grammar-n$level.csv" | tail -n +2 | awk -v s="$SOURCE_NAME" '{ print $0 "," s }' >> "$TMP"
done
mv "$TMP" "$OUT"
chmod 644 "$OUT"
echo "  gộp $(($(wc -l < "$OUT") - 1)) mẫu vào $OUT"
