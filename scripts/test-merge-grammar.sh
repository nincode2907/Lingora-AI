#!/bin/sh
# Thử scripts/merge-grammar.sh bằng tệp giả (không cần mạng): sh scripts/test-merge-grammar.sh
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
H='id,pattern,reading,romaji,level,meaning,formation,example_ja,example_en,tags,notes'
ok=0
check() { # $1: mô tả, $2: điều kiện (0 = đạt)
  if [ "$2" -eq 0 ]; then ok=$((ok + 1)); echo "  ok: $1"; else echo "  TRƯỢT: $1" >&2; exit 1; fi
}
mk() { # tạo thư mục $1 với 5 tệp hợp lệ
  mkdir -p "$1"
  for n in 5 4 3 2 1; do
    printf '%s\nx%s,〜x%s（note）,,x,N%s,means %s,A + x,例%s。,ex %s,tag,"a, b ""q"""\n' "$H" "$n" "$n" "$n" "$n" "$n" "$n" > "$1/grammar-n$n.csv"
  done
}

mk "$W/good"
sh "$HERE/merge-grammar.sh" "$W/good" "$W/out.csv" > /dev/null
[ "$(sed -n 1p "$W/out.csv")" = "$(printf '%s' "$H" | sed 's/,meaning,/,meaning_en,/'),source" ]; check "tiêu đề: meaning → meaning_en, thêm source" $?
[ "$(wc -l < "$W/out.csv")" -eq 6 ]; check "5 dòng mẫu + tiêu đề" $?
[ "$(sed -n 2p "$W/out.csv" | cut -d, -f1)" = "x5" ] && [ "$(sed -n 6p "$W/out.csv" | cut -d, -f1)" = "x1" ]; check "thứ tự n5 → n1" $?
[ "$(grep -c ',OpenJLPT$' "$W/out.csv")" -eq 5 ]; check "mọi dòng có source=OpenJLPT" $?
grep -q '"a, b ""q"""' "$W/out.csv"; check "ô trích dẫn giữ nguyên" $?

# BOM + CRLF ở một tệp
mk "$W/crlf"
{ printf '\357\273\277'; sed 's/$/\r/' "$W/crlf/grammar-n3.csv"; } > "$W/crlf/t" && mv "$W/crlf/t" "$W/crlf/grammar-n3.csv"
sh "$HERE/merge-grammar.sh" "$W/crlf" "$W/crlf.csv" > /dev/null
! grep -q "$(printf '\r')" "$W/crlf.csv" && [ "$(sed -n 1p "$W/crlf.csv" | cut -c1-3)" = "id," ]; check "bỏ BOM và CR" $?

# Dấu « " » lẻ → lỗi
mk "$W/quote"
printf '%s\nbad,〜bad,,b,N2,"multi\nline",f,e,e,t,n\n' "$H" > "$W/quote/grammar-n2.csv"
! sh "$HERE/merge-grammar.sh" "$W/quote" "$W/quote.csv" 2> "$W/err"; check "dấu \" lẻ: script dừng" $?
grep -q 'lẻ' "$W/err" && [ ! -e "$W/quote.csv" ]; check "dấu \" lẻ: báo lỗi, không ghi đầu ra" $?

# Dòng ghi cấp khác với tên tệp → lỗi
mk "$W/lvl"
printf '%s\nz,〜z,,z,N4,means,f,e,e,t,n\n' "$H" > "$W/lvl/grammar-n5.csv"
! sh "$HERE/merge-grammar.sh" "$W/lvl" "$W/lvl.csv" 2> "$W/err"; check "cấp lệch tên tệp: dừng" $?
grep -q 'N5' "$W/err"; check "cấp lệch tên tệp: báo đúng tệp" $?

# Tiêu đề khác nhau → lỗi
mk "$W/hdr"
sed -i.bak '1s/,notes$/,note/' "$W/hdr/grammar-n4.csv"
! sh "$HERE/merge-grammar.sh" "$W/hdr" "$W/hdr.csv" 2> /dev/null; check "tiêu đề các tệp khác nhau: dừng" $?

# Thiếu cột meaning → lỗi
mk "$W/nomean"
for n in 5 4 3 2 1; do sed -i.bak '1s/,meaning,/,gloss,/' "$W/nomean/grammar-n$n.csv"; done
! sh "$HERE/merge-grammar.sh" "$W/nomean" "$W/nomean.csv" 2> /dev/null; check "thiếu cột meaning: dừng" $?

# Thiếu tệp / tệp không có dòng mẫu → lỗi
mk "$W/missing"; rm "$W/missing/grammar-n1.csv"
! sh "$HERE/merge-grammar.sh" "$W/missing" "$W/missing.csv" 2> /dev/null; check "thiếu tệp: dừng" $?
mk "$W/empty"; printf '%s\n' "$H" > "$W/empty/grammar-n3.csv"
! sh "$HERE/merge-grammar.sh" "$W/empty" "$W/empty.csv" 2> /dev/null; check "tệp chỉ có tiêu đề: dừng" $?

echo "merge-grammar: $ok kiểm đạt"
