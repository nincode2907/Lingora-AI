// Phím tắt cho mọi màn chọn đáp án (Quick, Ôn tập, Đọc hiểu, câu dò, bài dò của Khảo sát): phím
// 1–9 chọn phương án theo thứ tự, phím 0 là "Không biết" (màn nào có), Enter / Space sang câu sau khi
// đã có kết quả. Hàm thuần: nhận sự kiện phím và trạng thái, trả hành động, để kiểm bằng `node --test`.

/** Chữ số của phím (hàng số trên hoặc bàn phím số), hoặc -1. Theo vị trí phím nên đúng cả bàn phím AZERTY. */
export function digitOf(e) {
  const m = /^(?:Digit|Numpad)([0-9])$/.exec(e?.code ?? '');
  if (m) return Number(m[1]);
  if (/^[0-9]$/.test(e?.key ?? '')) return Number(e.key);
  return -1;
}

/** Đang gõ chữ: ô nhập, ô văn bản, danh sách chọn hoặc vùng sửa được. */
export function isTypingTarget(t) {
  if (!t) return false;
  const tag = String(t.tagName ?? '').toUpperCase();
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || t.isContentEditable === true;
}

/** Phần tử tự xử lý Enter và phím cách khi đang focus: nút, liên kết, dòng mở/gấp. */
export function isControlTarget(t) {
  if (!t) return false;
  const tag = String(t.tagName ?? '').toUpperCase();
  if (tag === 'BUTTON' || tag === 'SUMMARY') return true;
  return tag === 'A' && (typeof t.hasAttribute !== 'function' || t.hasAttribute('href'));
}

function isEnterOrSpace(e) {
  return e.key === 'Enter' || e.key === ' ' || e.code === 'Space' || e.code === 'NumpadEnter';
}

/**
 * Hành động của một lần bấm phím ở màn chọn đáp án.
 *
 * `s`: `{ count, answered, busy, eliminated, zero, blocked }`
 *   - count: số phương án đang hiện;
 *   - answered: đã có kết quả (phím số thôi tác dụng, Enter / Space sang câu);
 *   - busy: đang gửi hoặc đang tải (bỏ qua mọi phím);
 *   - eliminated: chỉ số (từ 0) các phương án đã bị gợi ý loại;
 *   - zero: màn có lựa chọn "Không biết" cho phím 0;
 *   - blocked: phím đang thuộc về chỗ khác (bảng "Thêm" đang mở…).
 *
 * Trả `{ type: 'choose', index }`, `{ type: 'unknown' }`, `{ type: 'next' }` hoặc `null` (không làm gì).
 */
export function answerKeyAction(e, s) {
  if (!e || !s || e.repeat || e.ctrlKey || e.altKey || e.metaKey) return null;
  if (s.blocked || s.busy) return null;
  const t = e.target;
  if (isTypingTarget(t)) return null;
  // Focus đang ở thanh điều hướng: phím thuộc về điều hướng.
  if (typeof t?.closest === 'function' && t.closest('nav')) return null;
  if (isEnterOrSpace(e)) {
    if (!s.answered || isControlTarget(t)) return null;
    return { type: 'next' };
  }
  if (s.answered) return null;
  const d = digitOf(e);
  if (d < 0) return null;
  if (d === 0) return s.zero ? { type: 'unknown' } : null;
  const index = d - 1;
  if (index >= (s.count ?? 0)) return null;
  if ((s.eliminated ?? []).includes(index)) return null;
  return { type: 'choose', index };
}

/** Chữ hiện trên phương án thứ `i` (từ 0): "1"… "9"; quá 9 phương án thì không có phím. */
export function hotkeyLabel(i) {
  return i >= 0 && i < 9 ? String(i + 1) : '';
}

/**
 * Phương án của thẻ ôn đang hiện nếu là câu chọn đáp án (chọn nghĩa: `exercise.options`; bài ngữ
 * pháp dạng chọn đáp án: `exercise.data.options`), ngược lại mảng rỗng.
 */
export function choiceOptionsOf(card) {
  const ex = card?.exercise;
  // Bài ngữ pháp «chọn tình huống» cũng là chọn một phương án.
  if (ex?.type !== 'choice' && ex?.type !== 'situation') return [];
  const opts = card.grammar ? ex.data?.options : ex.options;
  return Array.isArray(opts) ? opts : [];
}

/** Chỉ số các phương án đã bị gợi ý loại (gợi ý mang `eliminate` là chữ của phương án). */
export function eliminatedIndexes(options, shownHints) {
  const gone = new Set((shownHints ?? []).map((h) => h?.eliminate).filter(Boolean));
  return (options ?? []).flatMap((o, i) => (gone.has(o) ? [i] : []));
}

/**
 * Trang có nhiều bài một lúc (trang mẫu Ngữ pháp): bài nhận phím tắt là bài `activeId` (bài vừa làm)
 * nếu còn trên trang, không thì bài đầu tiên chưa làm. `done`: object id bài → kết quả.
 */
export function activeExercise(list, activeId, done) {
  const all = list ?? [];
  return all.find((e) => e.id === activeId) ?? all.find((e) => !done?.[e.id]) ?? null;
}

/** Bài kế tiếp chưa làm sau bài `id` (hết thì quay về đầu trang), hoặc null khi đã làm hết. */
export function nextExercise(list, id, done) {
  const all = list ?? [];
  const i = all.findIndex((e) => e.id === id);
  const open = (e) => e.id !== id && !done?.[e.id];
  return all.slice(i + 1).find(open) ?? all.find(open) ?? null;
}
