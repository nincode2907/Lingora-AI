// Logic thuần của màn Lingora Coach (#/ai): tên loại việc, định dạng thời gian, gom việc theo loại,
// dựng thân lưu cài đặt model/effort. Không gọi API ở đây để test được bằng `node --test`.

/** Tên tiếng Việt của 13 loại việc AI (mã giữ nguyên ở máy chủ). */
export const KIND_LABELS = {
  word_enrich: 'Soạn từ',
  kanji_enrich: 'Soạn kanji',
  topic_tag: 'Gắn chủ đề',
  grammar_enrich: 'Giải thích ngữ pháp',
  grammar_exercises: 'Bài tập ngữ pháp',
  mistake_analysis: 'Phân tích lỗi sai',
  grammar_contrast: 'Đối chiếu hai mẫu',
  grammar_reexplain: 'Giảng lại mẫu',
  doc_extract: 'Rút từ tài liệu',
  doc_item_enrich: 'Soạn mục theo tài liệu',
  reading_passage: 'Bài đọc',
  plan_review: 'Rà lộ trình tuần',
  progress_evidence: 'Bằng chứng tiến bộ',
};

export const STATUS_LABELS = {
  pending: 'Chờ',
  running: 'Đang chạy',
  done: 'Xong',
  failed: 'Lỗi',
};

/** Gợi ý ngắn cho từng mức effort. */
export const REASONING_HINTS = {
  low: 'nhanh, rẻ',
  medium: 'cân bằng',
  high: 'kỹ hơn, chậm',
  xhigh: 'kỹ nhất, chậm nhất',
};

export function kindLabel(kind) {
  return KIND_LABELS[kind] ?? kind;
}

/** Thời gian gọi: `850 ms`, `12,3 giây`, `2 phút 5 giây`; chưa có thì `—`. */
export function formatDuration(ms) {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return '—';
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) {
    const s = (ms / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 1, minimumFractionDigits: 1 });
    return `${s} giây`;
  }
  const total = Math.round(ms / 1000);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return s ? `${m} phút ${s} giây` : `${m} phút`;
}

/** «gpt-6-luna · low»; việc chạy trước khi có cài đặt (không ghi model) thì `null`. */
export function modelLine(job) {
  if (!job?.model) return null;
  return job.reasoning ? `${job.model} · ${job.reasoning}` : job.model;
}

/** Nhãn trạng thái của một việc; việc chờ sau một lần lỗi là «Chờ thử lại». */
export function statusLabel(job) {
  if (job?.status === 'pending' && job?.error) return 'Chờ thử lại';
  return STATUS_LABELS[job?.status] ?? job?.status ?? '';
}

/** Việc lỗi, hoặc đang chờ lùi sau một lần lỗi, thì cho bấm «Thử lại». */
export function canRetry(job) {
  return job?.status === 'failed' || (job?.status === 'pending' && !!job?.error);
}

/**
 * Gom các việc theo loại (giữ thứ tự xuất hiện): số việc, số xong, số lỗi, thời gian trung bình
 * của các việc có đo.
 */
export function groupByKind(jobs) {
  const map = new Map();
  for (const j of jobs ?? []) {
    let g = map.get(j.kind);
    if (!g) {
      g = { kind: j.kind, total: 0, done: 0, failed: 0, timed: 0, sumMs: 0 };
      map.set(j.kind, g);
    }
    g.total += 1;
    if (j.status === 'done') g.done += 1;
    if (j.status === 'failed' || (j.status === 'pending' && j.error)) g.failed += 1;
    if (Number.isFinite(j.duration_ms)) {
      g.timed += 1;
      g.sumMs += j.duration_ms;
    }
  }
  return [...map.values()].map(({ sumMs, timed, ...g }) => ({
    ...g,
    avgMs: timed ? Math.round(sumMs / timed) : null,
  }));
}

/**
 * Mức riêng theo loại việc từ cài đặt đã tải: `{ kind: { model, reasoning } }` (trường trống là
 * `''`, nghĩa là theo mức chung).
 */
export function overridesByKind(settings) {
  const out = {};
  for (const o of settings?.overrides ?? []) {
    out[o.kind] = { model: o.model ?? '', reasoning: o.reasoning ?? '' };
  }
  return out;
}

/** Thân `PUT /api/ai/settings`: bỏ loại việc không đặt gì riêng. */
export function settingsPayload(model, reasoning, byKind) {
  const overrides = [];
  for (const [kind, o] of Object.entries(byKind ?? {})) {
    const m = o?.model || null;
    const r = o?.reasoning || null;
    if (m || r) overrides.push({ kind, model: m, reasoning: r });
  }
  return { model, reasoning, overrides };
}

/** Model và effort thực dùng cho một loại việc. */
export function effectiveChoice(model, reasoning, byKind, kind) {
  const o = byKind?.[kind];
  return { model: o?.model || model, reasoning: o?.reasoning || reasoning };
}
