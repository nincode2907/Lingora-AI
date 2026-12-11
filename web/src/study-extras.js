// Phần dạy kèm trong lúc học (đợt 2 của docs/coach-plan.md): câu ví dụ sau khi trả lời sai, nhãn chế độ
// của câu, khối giảng lại khi Coach can thiệp, từ chứa chữ ở mặt sau thẻ kanji. Hàm thuần, không gọi AI:
// mọi thứ lấy từ dữ liệu máy chủ đã gửi kèm câu.

/** Ba chế độ của một câu: học mới (có dẫn dắt), ôn (ngắn), Coach can thiệp (sai lặp lại ở nhiều ngày). */
export const MODE_LABELS = {
  new: 'Học mới',
  review: 'Ôn',
  intervene: 'Coach can thiệp',
};

/** Nhãn chế độ của câu; máy chủ cũ không gửi `mode` thì không hiện nhãn. */
export function modeOf(card) {
  const key = card?.mode;
  return key && MODE_LABELS[key] ? { key, label: MODE_LABELS[key] } : null;
}

/** Câu ví dụ đã lưu của từ (câu đầu tiên), hoặc null. */
export function exampleOf(card) {
  const ex = card?.word?.examples?.[0];
  return ex && ex.text ? ex : null;
}

/**
 * Câu ví dụ hiện dưới đáp án đúng sau khi trả lời sai (hoặc xem đáp án) ở câu chọn nghĩa / gõ cách đọc.
 * Thẻ lật đã có ví dụ ở mặt sau; bài ngữ pháp có lời phản hồi riêng.
 */
export function wrongExample(card, feedback) {
  if (!feedback || feedback.correct || card?.grammar) return null;
  return exampleOf(card);
}

/** Nghĩa tiếng Việt của từ (hoặc tiếng Anh tạm). */
function meaningsOf(entry) {
  const vi = entry?.meanings_vi?.value;
  if (Array.isArray(vi) && vi.length) return { text: vi.join('; '), provisional: false };
  const en = entry?.meanings ?? [];
  return en.length ? { text: en.slice(0, 3).join('; '), provisional: true } : null;
}

/**
 * Khối «giảng lại» sau khi trả lời một câu Coach can thiệp: nhắc lại điều cốt lõi của mục bằng dữ liệu đã
 * lưu. Từ: cách đọc, nghĩa, câu ví dụ. Chữ Hán: Hán Việt, nghĩa, 2–4 từ chứa chữ. Ngữ pháp: giải thích đầy
 * đủ (GrammarCard tự mở) và ghi chú phân biệt nếu có. Trả null khi không phải câu can thiệp.
 */
export function reteachOf(card, feedback) {
  if (!feedback || card?.mode !== 'intervene') return null;
  const note = card.intervene?.note ?? '';
  if (card.grammar) {
    return { kind: 'grammar', note, explanation: card.grammar.explanation_vi?.value ?? '' };
  }
  if (card.kanji) {
    const k = card.kanji;
    return {
      kind: 'kanji',
      note,
      head: k.literal,
      hanViet: (k.han_viet ?? []).join(', '),
      meaning: meaningsOf(k),
      words: (k.words ?? []).slice(0, 4),
    };
  }
  if (card.word) {
    const w = card.word;
    return {
      kind: 'word',
      note,
      head: w.written,
      reading: w.reading && w.reading !== w.written ? w.reading : '',
      meaning: meaningsOf(w),
      example: exampleOf(card),
    };
  }
  return null;
}

/** Chia chữ viết của từ để tô chữ Hán đang học: [{ text, hit }]. */
export function highlightLiteral(written, literal) {
  const text = String(written ?? '');
  if (!literal || !text.includes(literal)) return [{ text, hit: false }];
  const out = [];
  for (const [i, part] of text.split(literal).entries()) {
    if (i > 0) out.push({ text: literal, hit: true });
    if (part) out.push({ text: part, hit: false });
  }
  return out;
}

/**
 * Ghi chú cho âm Hán Việt của chữ: chỉ có âm AI điền (không có trong Unihan, ví dụ chữ Nhật tạo như 働)
 * thì ghi rõ là AI đoán, để không trông như đã xác thực. Máy chủ cũ không gửi cờ thì không ghi gì.
 */
export function hanVietNote(kanji) {
  if (!kanji?.han_viet?.length) return '';
  return kanji.han_viet_verified === false ? 'AI đoán, chưa có trong dữ liệu gốc' : '';
}

/**
 * Nhận xét Lingora Coach cho buổi vừa xong (mẫu 6 của docs/coach-mau.md): nhận định mới nhất của sự kiện
 * «sau buổi học» được tạo từ lúc buổi bắt đầu. Không có thì null (màn kết thúc không hiện khối này).
 */
export function sessionInsight(insights, since) {
  const t0 = Date.parse(since ?? '');
  if (!Number.isFinite(t0)) return null;
  const items = Array.isArray(insights?.items) ? insights.items : [];
  return (
    items.find((i) => i?.event === 'session' && i.text && Date.parse(i.created_at ?? '') >= t0) ?? null
  );
}

/** Số lần hỏi lại nhận xét của Coach ở màn kết thúc, và khoảng cách giữa hai lần (ms). */
export const COACH_POLL_TRIES = 6;
export const COACH_POLL_MS = 5000;
