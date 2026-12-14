// Bài giảng có cấu trúc của một mẫu ngữ pháp (Grammar Studio): máy chủ trả các khối thuộc bộ 9 khối
// cố định (đã kiểm khuôn); ở đây chỉ có phần tính chữ và thứ tự để giao diện dựng, không gọi AI.

/** Bộ khối cố định (khớp `BLOCK_TYPES` ở server/src/ai/lesson_schema.rs). */
export const BLOCK_TYPES = [
  'core',
  'formula',
  'examples',
  'comparison',
  'pitfall',
  'direction',
  'timeline',
  'logic',
  'conjugation',
];

/** Tiêu đề nhỏ của từng khối. */
export const BLOCK_TITLES = {
  core: 'Ý cốt lõi',
  formula: 'Công thức',
  examples: 'Ví dụ',
  comparison: 'So sánh',
  pitfall: 'Lỗi dễ mắc',
  direction: 'Ai làm cho ai',
  timeline: 'Trên trục thời gian',
  logic: 'Quan hệ giữa hai vế',
  conjugation: 'Cách chia',
};

/** Nhãn vai trong khối «logic». */
export const LOGIC_ROLES = {
  condition: 'Điều kiện',
  cause: 'Nguyên nhân',
  result: 'Kết quả',
  contrast: 'Đối lập',
};

/** Tên cách dạy (Pedagogy Skill) để hiện một dòng nhỏ “Cách giảng: …”. */
export const SKILL_LABELS = {
  'sentence-anatomy': 'phân tích thành phần câu',
  direction: 'sơ đồ hướng',
  timeline: 'trục thời gian',
  logic: 'sơ đồ quan hệ',
  'conjugation-rule': 'quy tắc chia',
  'nuance-contrast': 'so sánh sắc thái',
  'worked-examples': 'ví dụ phân tích',
};

/** Chỉ giữ khối thuộc bộ cố định (bản lưu cũ có khối lạ thì bỏ, không vỡ trang). */
export function knownBlocks(lesson) {
  return (lesson?.blocks ?? []).filter((b) => BLOCK_TYPES.includes(b?.type));
}

/**
 * Hàng của bảng so sánh: mẫu đang học lên đầu và được đánh dấu; mẫu khác có liên kết sang trang mẫu.
 * `selfId`: id mẫu đang mở.
 */
export function comparisonRows(block, selfId) {
  const items = block?.items ?? [];
  const rows = items.map((it) => ({
    id: it.pattern_id,
    pattern: it.pattern ?? `#${it.pattern_id}`,
    use: it.use_vi ?? '',
    example: it.example_ja ?? '',
    self: it.pattern_id === selfId,
  }));
  return [...rows.filter((r) => r.self), ...rows.filter((r) => !r.self)];
}

/** Mũi tên của sơ đồ hướng, với nhãn của hai nút (nút lạ thì dùng chính mã nút). */
export function directionRows(block) {
  const label = Object.fromEntries((block?.nodes ?? []).map((n) => [n.id, n.label_vi]));
  return (block?.arrows ?? []).map((a) => ({
    from: label[a.from] ?? a.from,
    to: label[a.to] ?? a.to,
    verb: a.label_ja ?? '',
    note: a.note_vi ?? '',
  }));
}

/** Sự kiện trên trục thời gian; `now` đánh dấu lúc nói (chỉ khi chỉ số hợp lệ). */
export function timelineRows(block) {
  const events = block?.events ?? [];
  const now = Number.isInteger(block?.now_index) && block.now_index < events.length ? block.now_index : -1;
  return events.map((e, i) => ({ label: e.label_vi ?? '', ja: e.ja ?? '', now: i === now }));
}

/** Câu ví dụ có tách thành phần thì trả các mảnh; không có thì `null`. */
export function exampleParts(item) {
  const parts = item?.parts;
  return Array.isArray(parts) && parts.length >= 2 ? parts : null;
}

/** Dòng nhỏ dưới tiêu đề bài: cách giảng (và “cách giảng khác” khi Coach đổi cách dạy). */
export function skillLine(lesson, alt = false) {
  const name = SKILL_LABELS[lesson?.skill];
  if (!name) return '';
  return alt ? `Cách giảng khác: ${name}` : `Cách giảng: ${name}`;
}

/**
 * Bài nào hiện trước: có cách giảng khác (Coach soạn vì cách trước chưa hiệu quả) thì mặc định hiện
 * cách khác, vẫn chuyển về bài chính được.
 */
export function defaultLessonTab(page) {
  if (page?.lesson_alt) return 'alt';
  if (page?.lesson) return 'main';
  return 'none';
}

// Ký hiệu tiếng Anh trong công thức (N, V, Noun…) → tiếng Việt, để bài giảng đã lưu không còn chữ tiếng
// Anh (nhanxet 14/12/2026: “một số ngữ pháp còn đi kèm tiếng Anh”). Chỉ đổi ký hiệu đứng riêng ở đầu chip.
const SLOT_VI = [
  [/^(?:Noun|N)(\d?)(?=$|[\s（(])/u, (_m, d) => `Danh từ${d ? ' ' + d : ''}`],
  [/^(?:Verb|V)ます語幹/u, () => 'Gốc động từ thể ます'],
  [/^(?:Verb|V)ます/u, () => 'Động từ thể ます'],
  [/^(?:Verb|V)辞書形/u, () => 'Động từ thể từ điển'],
  [/^(?:Verb|V)る(?=$|[\s（(])/u, () => 'Động từ thể từ điển'],
  [/^(?:Verb|V)て形?/u, () => 'Động từ thể て'],
  [/^(?:Verb|V)た形?/u, () => 'Động từ thể た'],
  [/^(?:Verb|V)ない形?/u, () => 'Động từ thể ない'],
  [/^(?:Verb|V)(?=$|[\s（(])/u, () => 'Động từ'],
  [/^い-?(?:Adj|A)(?=$|[\s（(])/u, () => 'Tính từ い'],
  [/^な-?(?:Adj|A)(?=$|[\s（(])/u, () => 'Tính từ な'],
  [/^(?:Adjective|Adj)(?=$|[\s（(])/u, () => 'Tính từ'],
];

/** Một chip của công thức với ký hiệu tiếng Anh đã đổi sang tiếng Việt (`N` → «Danh từ»). */
export function formulaPart(part) {
  const t = String(part ?? '').trim();
  for (const [re, to] of SLOT_VI) {
    if (re.test(t)) return t.replace(re, to);
  }
  return t;
}

/** Thay «Noun +», «Verb +» tiếng Anh trong lời giải thích đã lưu bằng tiếng Việt. */
export function vietSlots(text) {
  return String(text ?? '')
    .replace(/\bNoun\b/g, 'Danh từ')
    .replace(/\bVerb\b/g, 'Động từ')
    .replace(/\bAdjective\b/g, 'Tính từ');
}
