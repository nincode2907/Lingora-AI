// Tiện ích kana cho ô «gõ cách đọc». Máy chủ mới là nơi chấm; ở đây chỉ để báo sớm khi sếp gõ chữ
// Latinh (bàn phím chưa bật kana). Chưa có bộ đổi romaji → kana (chờ sếp quyết).

/** Katakana → hiragana. */
export function toHiragana(s) {
  return String(s ?? '').replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
}

/** Giống cách máy chủ so: katakana → hiragana, bỏ khoảng trắng (kể cả toàn khổ) và «・». */
export function normalizeKana(s) {
  return toHiragana(String(s ?? '').replace(/[\s　・]/g, ''));
}

const KANA = /^[ぁ-ゖァ-ヺー゛゜ゝゞヽヾ]+$/;

/** Chuỗi (đã bỏ khoảng trắng) chỉ gồm kana. */
export function isKanaOnly(s) {
  const t = String(s ?? '').replace(/[\s　・]/g, '');
  return t.length > 0 && KANA.test(t);
}

/** Có chữ Latinh: thường là bàn phím chưa bật kana. */
export function hasLatin(s) {
  return /[A-Za-z]/.test(String(s ?? ''));
}
