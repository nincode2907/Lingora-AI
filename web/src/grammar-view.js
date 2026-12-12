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

// Ghi chú cuối khoá mẫu có chữ La-tinh (tiếng Anh của OpenJLPT, hay bản tiếng Việt máy chủ đã thay vào).
// Ngoặc chỉ có chữ Nhật như «〜場合（は）» là một phần của mẫu, không tách.
const LATIN_NOTE = /^(.*?)\s*[（(]([^（()）]*[A-Za-z][^（()）]*)[）)]\s*$/;

/** Tách «〜に（đối tượng gián tiếp）» thành mẫu chính và ghi chú; không có ghi chú thì `note` rỗng. */
export function patternParts(text) {
  const t = String(text ?? '');
  const m = t.match(LATIN_NOTE);
  return m && m[1] ? { main: m[1], note: m[2] } : { main: t, note: '' };
}

/**
 * Tên mẫu để hiện: ghi chú tiếng Anh trong khoá («〜に（indirect object）») thay bằng `label_vi` (chuỗi hoặc
 * `{ value }`), chưa dịch thì bỏ ghi chú. Giống `display_pattern` ở máy chủ.
 */
export function patternName(pattern, labelVi) {
  const { main, note } = patternParts(pattern);
  if (!note) return main;
  const vi = String((typeof labelVi === 'string' ? labelVi : labelVi?.value) ?? '').trim();
  return vi ? `${main}（${vi}）` : main;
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

// ---------------------------------------------------------------------------------------------
// Grammar Studio: xem theo nhóm chức năng, gom các cách dùng của cùng một mẫu lõi

/**
 * Gom các mẫu có cùng phần lõi (`core` máy chủ tính: «〜に（destination）», «〜に（time）» → «に»)
 * thành một cụm, giữ thứ tự xuất hiện đầu tiên. Mỗi phần tử: `{ core, items }`; cụm một mẫu vẫn là
 * một phần tử (giao diện hiện như thẻ thường).
 */
export function clusterByCore(items) {
  const by = new Map();
  for (const g of items ?? []) {
    const k = g.core || g.pattern;
    if (!by.has(k)) by.set(k, []);
    by.get(k).push(g);
  }
  return [...by].map(([core, list]) => ({ core, items: list }));
}

/**
 * Chia danh sách theo nhóm chức năng (thứ tự của danh sách nhóm cố định). Một mẫu có thể nằm ở nhiều
 * nhóm. Mẫu chưa gắn nhóm vào phần cuối `key: ''`. Nhóm không có mẫu nào thì bỏ.
 */
export function groupSections(items, groups) {
  const sections = (groups ?? []).map((g) => ({ key: g.id, label: g.label, items: [] }));
  const at = new Map(sections.map((s) => [s.key, s]));
  const none = { key: '', label: 'Chưa gắn nhóm', items: [] };
  for (const it of items ?? []) {
    const gs = (it.groups ?? []).filter((g) => at.has(g));
    if (!gs.length) none.items.push(it);
    for (const g of gs) at.get(g).items.push(it);
  }
  return [...sections.filter((s) => s.items.length), ...(none.items.length ? [none] : [])];
}

/** Dòng tiến độ gắn nhóm (màn quản lý AI). */
export function groupingLine(p, aiEnabled, coach = 'Lingora Coach') {
  if (!p?.total) return { text: '', canTag: false };
  const done = `Đã gắn nhóm ${p.tagged}/${p.total} mẫu`;
  if (p.in_flight > 0) {
    return {
      text: aiEnabled ? `${done}; đang gắn ${p.in_flight} mẫu…` : `${done}; ${p.in_flight} mẫu chờ ${coach} kết nối.`,
      canTag: false,
    };
  }
  if (p.failed > 0) return { text: `${done}; ${p.failed} mẫu gắn chưa được, bấm lại để thử.`, canTag: true };
  return { text: done, canTag: p.pending > 0 };
}

/**
 * Câu đúng nhưng không dùng mẫu đang luyện (máy chủ báo `off_target`, ví dụ へ khi bài luyện に): lời
 * giải thích ngắn. Đáp án mẫu là đáp án đầu trong `expected` («に / へ»). `null` khi không cần nói.
 */
export function offTargetNote(feedback) {
  if (!feedback?.correct || !feedback.offTarget) return null;
  const model = String(feedback.expected ?? '').split(' / ')[0].trim();
  const given = String(feedback.given ?? '').trim();
  return {
    title: 'Câu của sếp đúng!',
    text: `${model ? `Bài này đang luyện “${model}”. ` : ''}${given ? `Sếp dùng “${given}”, cũng là một cách diễn đạt tự nhiên. ` : ''}Em sẽ kiểm tra lại mẫu này bằng một câu khác.`,
  };
}
