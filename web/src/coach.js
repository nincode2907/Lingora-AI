// Logic thuần của màn Lingora Coach (#/ai): tên loại việc, định dạng thời gian, gom việc theo loại,
// dựng thân lưu cài đặt model/effort. Không gọi API ở đây để test được bằng `node --test`.

/** Tên tiếng Việt của các loại việc AI (mã giữ nguyên ở máy chủ). */
export const KIND_LABELS = {
  word_enrich: 'Soạn từ',
  kanji_enrich: 'Soạn kanji',
  topic_tag: 'Gắn chủ đề',
  grammar_enrich: 'Giải thích ngữ pháp',
  grammar_exercises: 'Bài tập ngữ pháp',
  mistake_analysis: 'Phân tích lỗi sai',
  grammar_contrast: 'Đối chiếu hai mẫu',
  grammar_reexplain: 'Giảng lại mẫu',
  grammar_gloss: 'Dịch nhanh mẫu ngữ pháp',
  word_gloss: 'Dịch nhanh nghĩa từ',
  doc_extract: 'Rút từ tài liệu',
  doc_item_enrich: 'Soạn mục theo tài liệu',
  reading_passage: 'Bài đọc',
  plan_review: 'Rà lộ trình tuần',
  progress_evidence: 'Bằng chứng tiến bộ',
  coach_session: 'Nhận định sau buổi học',
  coach_weekly: 'Tổng kết tuần',
  coach_goal: 'Nhận định khi đổi mục tiêu',
  coach_daily: 'Lời chào đầu ngày',
  coach_pace: 'Tư vấn nhịp học',
  path_units: 'Nhóm bài thành Unit',
  coach_chat_plan: 'Chat: chọn số liệu cần xem',
  coach_chat_answer: 'Chat: viết lời đáp',
  grammar_lesson: 'Bài giảng ngữ pháp',
  grammar_group: 'Gắn nhóm mẫu ngữ pháp',
  unit_plan: 'Kế hoạch dạy của Unit',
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

/** Effort riêng theo loại việc từ cài đặt đã tải: `{ kind: reasoning }`. */
export function overridesByKind(settings) {
  const out = {};
  for (const o of settings?.overrides ?? []) {
    out[o.kind] = o.reasoning;
  }
  return out;
}

/** Model riêng theo loại việc từ cài đặt đã tải: `{ kind: model }` (loại không đặt model thì không có). */
export function modelsByKind(settings) {
  const out = {};
  for (const o of settings?.overrides ?? []) {
    if (o.model) out[o.kind] = o.model;
  }
  return out;
}

/**
 * Thân `PUT /api/ai/settings`: bỏ loại việc để trống cả hai (`''` = theo mức chung). Loại chỉ đặt
 * model riêng thì mức suy luận ghi theo mức chung lúc lưu (máy chủ cần mức suy luận ở mỗi dòng riêng).
 */
export function settingsPayload(model, reasoning, byKind, modelByKind = {}) {
  const overrides = [];
  const kinds = new Set([...Object.keys(byKind ?? {}), ...Object.keys(modelByKind ?? {})]);
  for (const kind of kinds) {
    const r = byKind?.[kind] || '';
    const m = modelByKind?.[kind] || '';
    if (!r && !m) continue;
    const o = { kind, reasoning: r || reasoning };
    if (m) o.model = m;
    overrides.push(o);
  }
  return { model, reasoning, overrides };
}

// ---- Cách nói đời thường cho phần mặc định của màn Coach (mã việc, khoá đầu vào, lỗi gốc chỉ nằm ở «Chi tiết kỹ thuật») ----

/** Câu mô tả một việc bằng lời thường, ví dụ «Soạn nghĩa và mẹo nhớ cho một chữ kanji». */
const PLAIN_TITLES = {
  word_enrich: 'Soạn nghĩa tiếng Việt và câu ví dụ cho một từ',
  kanji_enrich: 'Soạn nghĩa và mẹo nhớ cho một chữ kanji',
  topic_tag: 'Gắn chủ đề cho từ',
  grammar_enrich: 'Viết giải thích cho một mẫu ngữ pháp',
  grammar_exercises: 'Soạn bài tập cho một mẫu ngữ pháp',
  mistake_analysis: 'Xem lại một câu trả lời sai',
  grammar_contrast: 'So sánh hai mẫu dễ nhầm',
  grammar_reexplain: 'Giảng lại một mẫu hay bị sai',
  grammar_gloss: 'Dịch nghĩa ngắn cho một lô mẫu ngữ pháp',
  word_gloss: 'Dịch nghĩa ngắn cho một lô từ còn nghĩa tiếng Anh',
  doc_extract: 'Đọc một đoạn tài liệu, rút từ và mẫu ngữ pháp',
  doc_item_enrich: 'Soạn mục sếp chọn từ tài liệu',
  reading_passage: 'Viết một bài đọc',
  plan_review: 'Rà lộ trình tuần này',
  progress_evidence: 'Tổng hợp bằng chứng tiến bộ',
  coach_session: 'Nhìn lại buổi học vừa xong',
  coach_weekly: 'Viết tổng kết tuần',
  coach_goal: 'Xem lại chiến lược sau khi đổi mục tiêu',
  coach_daily: 'Chuẩn bị lời chào và kế hoạch hôm nay',
  coach_pace: 'So sánh các phương án nhịp học',
  path_units: 'Nhóm các bài sắp học thành Unit',
  coach_chat_plan: 'Đọc câu hỏi của sếp và chọn số liệu cần xem',
  coach_chat_answer: 'Viết lời đáp cho câu hỏi của sếp',
  grammar_lesson: 'Soạn bài giảng có cấu trúc cho một mẫu ngữ pháp',
  grammar_group: 'Gắn nhóm chức năng cho một lô mẫu ngữ pháp',
  unit_plan: 'Soạn kế hoạch dạy cho Unit sắp học',
};

/**
 * Tóm tắt một việc thành một câu cho người dùng. Khoá đầu vào dạng «learned:1,2,3» thành «từ N từ đã học»,
 * không để lộ danh sách mã.
 */
export function summarizeJob(job) {
  const base = PLAIN_TITLES[job?.kind] ?? kindLabel(job?.kind);
  const key = String(job?.input_key ?? '');
  if (job?.kind === 'reading_passage') {
    if (key.startsWith('learned:')) {
      const n = key.slice('learned:'.length).split(',').filter(Boolean).length;
      return n ? `Viết bài đọc từ ${n} từ đã học` : base;
    }
    if (key.startsWith('comeback:')) return 'Viết bài đọc chào mừng quay lại';
  }
  return base;
}

/**
 * Vấn đề của lần chạy trước, nói bằng lời thường («đoạn văn quá ngắn (85/150 ký tự)»); không có lỗi thì chuỗi rỗng.
 * Lỗi gốc của máy chủ chỉ nằm ở «Chi tiết kỹ thuật».
 */
export function lastProblem(job) {
  const raw = String(job?.error ?? '');
  const e = raw.toLowerCase();
  if (!e) return '';
  const m = raw.match(/cần\s*(\d+)\s*[–-]\s*(\d+)\s*ký tự,\s*có\s*(\d+)/i);
  if (m) {
    const [min, max, got] = [Number(m[1]), Number(m[2]), Number(m[3])];
    if (got < min) return `đoạn văn quá ngắn (${got}/${min} ký tự)`;
    if (got > max) return `đoạn văn quá dài (${got}/${max} ký tự)`;
  }
  if (e.includes('khuôn') || e.includes('schema')) return 'kết quả chưa đúng yêu cầu nên bị bỏ';
  if (e.includes('không trả lời') || e.includes('timeout') || e.includes('hết giờ') || e.includes('kết nối')) {
    return 'Lingora Coach không phản hồi';
  }
  return 'gặp lỗi khi chạy';
}

/** Câu giải thích việc chưa xong: «Lần trước: đoạn văn quá ngắn (85/150 ký tự).» */
export function plainReason(job) {
  const p = lastProblem(job);
  return p ? `Lần trước: ${p}.` : 'Việc chưa hoàn tất.';
}

/** Việc đang chờ hoặc đang chạy (chưa có lỗi): phần «Đang chuẩn bị». */
export function isPreparing(job) {
  return job?.status === 'running' || (job?.status === 'pending' && !job?.error);
}

/**
 * Số liệu cho «Coach đang chuẩn bị»: số việc đang chuẩn bị (chạy hoặc chờ, chưa lỗi), số việc cần thử lại
 * (lỗi, hoặc chờ sau một lần lỗi) và số việc khác trong hàng đợi nằm ngoài danh sách gần nhất.
 * Việc chờ có `error` thuộc «Cần thử lại», không đếm là đang chuẩn bị. Việc `failed` không nằm trong
 * `counts.pending/running` nên không trừ vào phần «khác».
 */
export function preparingSummary(jobs) {
  const recent = jobs?.recent ?? [];
  const preparing = recent.filter(isPreparing).length;
  const retry = recent.filter(canRetry).length;
  const erroredPending = recent.filter((j) => j.status === 'pending' && j.error).length;
  const waiting = jobs ? (jobs.counts?.pending ?? 0) + (jobs.counts?.running ?? 0) : 0;
  const others = Math.max(0, waiting - erroredPending - preparing);
  return { preparing, retry, others };
}
