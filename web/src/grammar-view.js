// Logic thuần của danh sách «Ngữ pháp» (#/grammar): hiện tiếng Việt trước, tiếng Anh khi chưa dịch,
// tìm cả theo nghĩa tiếng Việt, nút «Dịch» theo bộ lọc cấp và dòng tiến độ. Không gọi API ở đây để
// test được bằng `node --test`.

const TRAILING_NOTE = /^(.*?)\s*[（(]([^（()）]+)[）)]\s*$/;

/**
 * Tách khoá mẫu như «〜に（destination）» thành mẫu chính và ghi chú. Máy chủ gửi `label_en` cho ghi chú
 * tiếng Anh thật (ngoặc chỉ có chữ Nhật như «〜場合（は）» không phải ghi chú), nên chỉ tách khi có `label_en`.
 */
export function splitPattern(g) {
  const pattern = String(g?.pattern ?? '');
  if (!g?.label_en) return { main: pattern, note: '' };
  const m = pattern.match(TRAILING_NOTE);
  return m && m[1] ? { main: m[1], note: m[2] } : { main: pattern, note: '' };
}

/**
 * Chữ hiện trên một thẻ: tiếng Việt khi đã có, không thì tiếng Anh của OpenJLPT kèm cờ `*En` để
 * giao diện gắn dấu «EN» nhỏ.
 */
export function tileText(g) {
  const { main, note } = splitPattern(g);
  const label = g?.label_vi || note || '';
  const meaning = g?.meaning_vi || g?.meaning_en || '';
  return {
    main,
    label,
    labelEn: !!label && !g?.label_vi,
    meaning,
    meaningEn: !!meaning && !g?.meaning_vi,
  };
}

/** Bỏ dấu và hạ chữ thường để «vi» khớp «vì»; kana giữ nguyên (dấu đục tách rời nhưng đồng nhất hai phía). */
export function fold(text) {
  return String(text ?? '')
    .toLowerCase()
    .replace(/đ/g, 'd')
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '');
}

/** Mẫu khớp từ khoá (đã `fold`): theo mẫu, nghĩa tiếng Anh, nghĩa tiếng Việt và hai ghi chú. */
export function matchesQuery(g, foldedQuery) {
  if (!foldedQuery) return true;
  return [g.pattern, g.meaning_en, g.meaning_vi, g.label_en, g.label_vi].some((t) =>
    fold(t).includes(foldedQuery),
  );
}

/** Số liệu dịch của bộ lọc: một cấp (1–5) hoặc `0` là «Tất cả». */
export function countsFor(translation, level) {
  const zero = { total: 0, translated: 0, pending: 0, in_flight: 0, failed: 0 };
  if (!translation) return zero;
  if (!level) return { ...zero, ...(translation.all ?? {}) };
  return { ...zero, ...((translation.levels ?? []).find((l) => l.level === level) ?? {}) };
}

/** «Dịch N5 sang tiếng Việt» / «Dịch tất cả». */
export function translateLabel(level) {
  return level ? `Dịch N${level} sang tiếng Việt` : 'Dịch tất cả';
}

/**
 * Trạng thái nút «Dịch»: ẩn khi không còn gì để dịch; tắt khi mọi mẫu còn lại đã nằm trong việc đang
 * chờ hoặc chạy (hoặc đang gửi yêu cầu); còn lại bấm được (mẫu dịch lỗi cũng bấm lại để thử lại).
 */
export function translateButton(level, counts, busy = false, aiEnabled = true) {
  if (!counts || counts.pending <= 0) return { hidden: true, disabled: true, label: translateLabel(level) };
  const allQueued = counts.in_flight >= counts.pending;
  return {
    hidden: false,
    disabled: busy || allQueued,
    label: allQueued ? (aiEnabled ? 'Đang dịch…' : 'Đã xếp vào hàng đợi') : translateLabel(level),
  };
}

/**
 * Dòng tiến độ dưới bộ lọc. `kind`: `translating` (đang dịch, Coach nối), `queued` (đã xếp, chờ Coach
 * kết nối), `failed` (có việc dịch lỗi), `done`, `partial` (chưa dịch, chưa xếp việc), `empty`.
 */
export function progressLine(counts, aiEnabled, coach = 'Lingora Coach') {
  const c = counts ?? { total: 0, translated: 0, pending: 0, in_flight: 0, failed: 0 };
  if (!c.total) return { kind: 'empty', text: '', done: '' };
  const done = `Đã dịch ${c.translated}/${c.total} mẫu`;
  if (c.in_flight > 0) {
    return aiEnabled
      ? { kind: 'translating', text: `Đang dịch ${c.in_flight} mẫu…`, done }
      : {
          kind: 'queued',
          text: `Đã xếp ${c.in_flight} mẫu vào hàng đợi, sẽ dịch khi ${coach} kết nối.`,
          done,
        };
  }
  if (c.failed > 0) {
    return { kind: 'failed', text: `${c.failed} mẫu dịch chưa được, bấm Dịch để thử lại.`, done };
  }
  return { kind: c.pending > 0 ? 'partial' : 'done', text: '', done };
}
