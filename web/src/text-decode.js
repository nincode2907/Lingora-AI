// Giải mã tệp chữ tiếng Nhật ngay ở trình duyệt (máy chủ chỉ nhận chữ đã giải mã).
// Thử lần lượt UTF-8 → Shift_JIS → EUC-JP bằng TextDecoder có sẵn (chế độ `fatal`: byte sai là
// bỏ cách mã đó). Nhiều cách cùng giải được thì chọn bản có tỉ lệ chữ Nhật cao nhất. Có BOM thì theo BOM.

export const ENCODINGS = ['utf-8', 'shift_jis', 'euc-jp'];

const LABELS = { 'utf-8': 'UTF-8', 'utf-16le': 'UTF-16', 'utf-16be': 'UTF-16', shift_jis: 'Shift_JIS', 'euc-jp': 'EUC-JP' };

export function encodingLabel(enc) {
  return LABELS[enc] ?? enc;
}

function tryDecode(enc, bytes) {
  try {
    return new TextDecoder(enc, { fatal: true, ignoreBOM: false }).decode(bytes);
  } catch {
    return null;
  }
}

// Điểm «giống tiếng Nhật»: tỉ lệ kana, kanji, dấu câu Nhật trên số ký tự không phải khoảng trắng;
// trừ điểm ký tự điều khiển và chữ nửa khổ hiếm gặp (dấu hiệu giải mã nhầm).
export function japaneseScore(text) {
  let good = 0;
  let bad = 0;
  let total = 0;
  for (const ch of text) {
    if (/\s/.test(ch)) continue;
    total += 1;
    const c = ch.codePointAt(0);
    if (
      (c >= 0x3040 && c <= 0x30ff) || // hiragana, katakana
      (c >= 0x4e00 && c <= 0x9fff) || // kanji thường dùng
      (c >= 0x3000 && c <= 0x303f) || // dấu câu Nhật
      (c >= 0xff01 && c <= 0xff5e) // chữ toàn khổ
    ) {
      good += 1;
    } else if (c < 0x20 || (c >= 0x7f && c <= 0x9f) || (c >= 0xff61 && c <= 0xff9f)) {
      bad += 1;
    }
  }
  return total === 0 ? 0 : (good - 2 * bad) / total;
}

/**
 * Giải mã `bytes` (ArrayBuffer hoặc Uint8Array). Trả `{ text, encoding }`;
 * ném lỗi tiếng Việt khi không cách nào giải được.
 */
export function decodeJapaneseText(bytes) {
  const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (u8.length >= 3 && u8[0] === 0xef && u8[1] === 0xbb && u8[2] === 0xbf) {
    const text = tryDecode('utf-8', u8);
    if (text !== null) return { text, encoding: 'utf-8' };
  }
  if (u8.length >= 2 && u8[0] === 0xff && u8[1] === 0xfe) {
    const text = tryDecode('utf-16le', u8);
    if (text !== null) return { text, encoding: 'utf-16le' };
  }
  if (u8.length >= 2 && u8[0] === 0xfe && u8[1] === 0xff) {
    const text = tryDecode('utf-16be', u8);
    if (text !== null) return { text, encoding: 'utf-16be' };
  }
  // UTF-8 hợp lệ gần như không bao giờ là Shift_JIS/EUC-JP nhầm: giải được là nhận.
  const utf8 = tryDecode('utf-8', u8);
  if (utf8 !== null) return { text: utf8, encoding: 'utf-8' };
  let best = null;
  for (const enc of ENCODINGS.slice(1)) {
    const text = tryDecode(enc, u8);
    if (text === null) continue;
    const score = japaneseScore(text);
    if (!best || score > best.score) best = { text, encoding: enc, score };
  }
  if (!best) {
    throw new Error('Không đọc được tệp: không phải chữ UTF-8, Shift_JIS hay EUC-JP. Sếp mở tệp, chép chữ rồi dán vào ô «Dán chữ».');
  }
  return { text: best.text, encoding: best.encoding };
}
