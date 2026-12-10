// Cách đọc của câu ví dụ trên thẻ: furigana từng chữ (<ruby>) khi câu lưu kèm cách đọc theo từng
// thành phần (`tokens`), không thì một dòng kana cho cả câu (`reading`). Không có cách đọc đã lưu
// thì không hiện gì thêm (không gọi AI).

const KANJI = /[㐀-鿿々〆]/;

/** Katakana → hiragana (cách đọc từ bộ tách từ thường viết bằng katakana). */
export function kataToHira(s) {
  return String(s ?? '').replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
}

/**
 * Các đoạn của câu để dựng `<ruby>`: `[{ text, rt? }]`, `rt` là furigana của đoạn có chữ Hán. Trả
 * `null` khi không dựng được (không có thành phần, thành phần không khớp câu, hoặc không chữ Hán
 * nào có cách đọc): khi đó dùng [`readingLine`].
 */
export function rubySegments(sentence) {
  const text = sentence?.text;
  const tokens = sentence?.tokens;
  if (typeof text !== 'string' || !Array.isArray(tokens) || tokens.length === 0) return null;
  const out = [];
  let pos = 0;
  let any = false;
  for (const t of tokens) {
    const surface = t?.surface;
    if (typeof surface !== 'string' || surface === '') return null;
    const at = text.indexOf(surface, pos);
    if (at < 0) return null;
    if (at > pos) out.push({ text: text.slice(pos, at) });
    const rt = KANJI.test(surface) ? kataToHira(t.reading).trim() : '';
    if (rt && rt !== surface) {
      out.push({ text: surface, rt });
      any = true;
    } else {
      out.push({ text: surface });
    }
    pos = at + surface.length;
  }
  if (pos < text.length) out.push({ text: text.slice(pos) });
  return any ? out : null;
}

/** Dòng kana của cả câu (chỉ khi đã lưu và khác chữ viết), hoặc `null`. */
export function readingLine(sentence) {
  const r = typeof sentence?.reading === 'string' ? sentence.reading.trim() : '';
  if (!r || r === String(sentence?.text ?? '').trim()) return null;
  return r;
}
