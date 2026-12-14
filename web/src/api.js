// Gọi API của máy chủ. Lỗi trả về dạng { error: "...", code?: "..." } (tiếng Việt);
// lỗi ném ra có thêm `status` (mã HTTP) và `code` để màn hình xử lý riêng từng trường hợp.
// Chữ trả về đi qua `plainQuotesDeep`: dấu «» trong chữ đã lưu hay chữ AI viết hiện thành “” (ticket #54).

import { plainQuotes, plainQuotesDeep } from './text-decode.js';

async function request(method, path, body, raw) {
  const init = { method, headers: {} };
  if (raw !== undefined) {
    // Gửi nguyên tệp (PDF) trong thân yêu cầu.
    init.headers['Content-Type'] = raw.type || 'application/octet-stream';
    init.body = raw.body;
  } else if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  let res;
  try {
    res = await fetch(`/api${path}`, init);
  } catch {
    throw new Error('Không kết nối được máy chủ. Kiểm tra mạng hoặc container.');
  }
  let data = null;
  try {
    data = plainQuotesDeep(await res.json());
  } catch {
    // Thân không phải JSON.
  }
  if (!res.ok) {
    const err = new Error(plainQuotes(data?.error) || `Máy chủ báo lỗi ${res.status}`);
    err.status = res.status;
    err.code = data?.code ?? null;
    throw err;
  }
  if (method === 'GET') cache.set(path, data);
  else cache.clear();
  return data;
}

// Bản trả lời gần nhất của mỗi lệnh GET, để màn mở lại hiện ngay số cũ rồi cập nhật khi có số mới
// (không phải chờ khung trống). Mọi lệnh ghi (POST/PUT) xoá hết, vì có thể đổi số ở màn khác.
const cache = new Map();

/**
 * Dữ liệu GET lần trước của một đường dẫn (đúng chuỗi như trong `api`, ví dụ '/summary', '/today'),
 * hoặc undefined nếu chưa có. Dùng làm giá trị đầu của $state rồi vẫn gọi api như thường.
 * Chỉ dùng cho màn xem (tổng quan, danh sách); không dùng cho hàng thẻ ôn hay phiên học
 * ('/review/queue', '/quick/...', '/reading/next'), vì thẻ cũ có thể đã được trả lời.
 */
export function peek(path) {
  return cache.get(path);
}

const enc = encodeURIComponent;

export const api = {
  summary: () => request('GET', '/summary'),
  queue: () => request('GET', '/review/queue'),
  answer: (cardId, body) => request('POST', `/cards/${cardId}/answer`, body),
  // Thang gợi ý: bước 1 hoặc 2 (chỉ đọc dữ liệu đã lưu, không gọi AI).
  hint: (cardId, { step, exercise_id, contrast_with }) => {
    const q = new URLSearchParams({ step: String(step) });
    if (exercise_id != null) q.set('exercise_id', String(exercise_id));
    if (contrast_with != null) q.set('contrast_with', String(contrast_with));
    return request('GET', `/cards/${cardId}/hint?${q}`);
  },
  known: (itemId) => request('POST', `/items/${itemId}/known`),
  // Thời gian xem trang “Kiến thức mới” của một mục (đo thời gian giảng, C1).
  intro: (itemId, ms, skipped = false) => request('POST', `/items/${itemId}/intro`, { ms, skipped }),
  guidedAnswer: (body) => request('POST', '/guided/answer', body),
  drop: (itemId) => request('POST', `/items/${itemId}/drop`),
  kanji: (ch) => request('GET', `/kanji/${enc(ch)}`),
  practiceKanji: (ch) => request('POST', `/kanji/${enc(ch)}/practice`),
  kanjiSuggestions: () => request('GET', '/kanji/suggestions'),
  component: (ch, all = false) => request('GET', `/components/${enc(ch)}${all ? '?all=1' : ''}`),
  coverage: () => request('GET', '/stats/coverage'),
  // Kế hoạch dạy của Unit (chế độ nâng cao trong chi tiết Unit): xem và sửa tay, không gọi AI.
  unitPlan: (seq) => request('GET', `/units/${seq}/plan`),
  editUnitPlan: (seq, body) => request('PUT', `/units/${seq}/plan`, body),

  // Bài học, sửa tay, soạn lại (AI chạy ở nền; các lệnh này chỉ xếp việc).
  lessons: () => request('GET', '/lessons'),
  createLesson: (body) => request('POST', '/lessons', body),
  lesson: (id) => request('GET', `/lessons/${id}`),
  scheduleLesson: (id) => request('POST', `/lessons/${id}/schedule`),
  regenerateLesson: (id) => request('POST', `/lessons/${id}/regenerate`),
  regenerateItem: (id) => request('POST', `/items/${id}/regenerate`),
  editField: (id, field, value) => request('PUT', `/items/${id}/fields/${enc(field)}`, { value }),
  topics: () => request('GET', '/topics'),
  tagTopics: (level) => request('POST', '/topics/tag', { level }),
  aiJobs: (status) => request('GET', `/ai/jobs${status ? `?status=${enc(status)}` : ''}`),
  retryJob: (id) => request('POST', `/ai/jobs/${id}/retry`),
  aiStats: () => request('GET', '/ai/stats'),
  // Lingora Coach: cài đặt model/effort, trạng thái kết nối codex-server (không gọi AI).
  aiSettings: () => request('GET', '/ai/settings'),
  saveAiSettings: (body) => request('PUT', '/ai/settings', body),
  aiHealth: () => request('GET', '/ai/health'),

  // Lingora Coach «người đồng hành»: mọi lệnh GET chỉ đọc kết quả đã lưu (không gọi AI); POST accept/reject
  // và seen chỉ ghi quyết định của sếp, cũng không gọi AI.
  coachBrief: () => request('GET', '/coach/brief'),
  coachInsights: (limit = 20) => request('GET', `/coach/insights?limit=${limit}`),
  coachInsightsSeen: () => request('POST', '/coach/insights/seen'),
  coachWeekly: () => request('GET', '/coach/weekly'),
  coachProposals: () => request('GET', '/coach/proposals'),
  coachAccept: (id) => request('POST', `/coach/proposals/${id}/accept`),
  coachReject: (id) => request('POST', `/coach/proposals/${id}/reject`),
  coachMemory: () => request('GET', '/coach/memory'),

  // Ngữ pháp: danh sách theo cấp, trang mẫu, liên kết sửa tay, thử bài, «tính là đúng», câu sai.
  grammar: (level) => request('GET', `/grammar${level ? `?level=${level}` : ''}`),
  // Dịch nhanh nghĩa ngắn và ghi chú của danh sách (chỉ xếp việc nền, không gọi AI); GET là tiến độ.
  translateGrammar: (level) => request('POST', '/grammar/translate', { level: level ?? null }),
  grammarTranslation: () => request('GET', '/grammar/translate'),
  grammarPage: (id) => request('GET', `/grammar/${id}`),
  scheduleGrammar: (id) => request('POST', `/grammar/${id}/schedule`),
  // «Bắt đầu học»: soạn bài giảng và bài tập nếu chưa có; không tạo thẻ ôn.
  learnGrammar: (id) => request('POST', `/grammar/${id}/learn`),
  // Làm thử ở trang mẫu: chấm ngay, ghi lượt làm thử, không vào lịch ôn.
  practiceGrammar: (id, body) => request('POST', `/grammar/${id}/practice`, body),
  // Gắn nhóm chức năng cho mẫu chưa có nhóm (màn quản lý AI).
  tagGrammarGroups: () => request('POST', '/grammar/groups'),
  grammarGrouping: () => request('GET', '/grammar/groups'),
  regenerateGrammar: (id) => request('POST', `/grammar/${id}/regenerate`),
  addLink: (id, kind, targetId) => request('POST', `/grammar/${id}/links`, { kind, target_id: targetId }),
  removeLink: (id, kind, targetId) =>
    request('POST', `/grammar/${id}/links/remove`, { kind, target_id: targetId }),
  // Luôn gửi thân JSON (máy chủ đọc `{ save_answer }`).
  overrideLog: (logId, body = { save_answer: false }) => request('POST', `/logs/${logId}/override`, body),
  guessedLog: (logId) => request('POST', `/logs/${logId}/guessed`, {}),
  // «Bài này có vấn đề?»: gỡ bài, loại lượt trả lời khỏi đánh giá, xếp lại lịch ôn từ các lượt hợp lệ.
  reportLog: (logId, body) => request('POST', `/logs/${logId}/report`, body),
  mistakes: () => request('GET', '/mistakes'),

  // Tài liệu của sếp (Mốc 4): dán chữ, tệp chữ đã giải mã ở trình duyệt, PDF gửi nguyên tệp.
  documents: () => request('GET', '/documents'),
  createDocument: (body) => request('POST', '/documents', body),
  uploadPdf: (file, title) => {
    const q = new URLSearchParams({ name: file.name });
    if (title) q.set('title', title);
    return request('POST', `/documents/pdf?${q}`, undefined, { body: file, type: 'application/pdf' });
  },
  document: (id) => request('GET', `/documents/${id}`),
  acceptCandidates: (id, candidateIds) =>
    request('POST', `/documents/${id}/accept`, { candidate_ids: candidateIds }),

  // Đọc hiểu và hồ sơ kỹ năng.
  readingNext: () => request('GET', '/reading/next'),
  readingAnswer: (id, body) => request('POST', `/reading/${id}/answer`, body),
  profileSkills: () => request('GET', '/profile/skills'),

  // Buổi 5 phút (Lingora Quick).
  quickStart: () => request('POST', '/quick/start'),
  quickSummary: (id) => request('GET', `/quick/${id}`),
  quickFinish: (id, outcome) => request('POST', `/quick/${id}/finish`, { outcome }),
  // Mục cần củng cố của các lượt trả lời từ `since` (màn kết thúc của Ôn tập).
  weakSince: (since) => request('GET', `/weak?since=${enc(since)}`),

  // Mốc 5: mục tiêu, bài dò đầu vào, lộ trình, màn hình hôm nay, câu dò, tiến bộ.
  goal: () => request('GET', '/goal'),
  setGoal: (body) => request('POST', '/goal', body),
  placementStart: (selfLevel) => request('POST', '/placement/start', { self_level: selfLevel ?? null }),
  placementSubmit: (id, answers) => request('POST', `/placement/${id}/submit`, { answers }),
  knownBulk: (level, kinds = []) => request('POST', '/profile/known-bulk', { level, kinds }),
  roadmap: () => request('GET', '/roadmap'),
  roadmapForecast: () => request('GET', '/roadmap/forecast'),
  forecastHistory: () => request('GET', '/roadmap/forecast-history'),
  roadmapSimulate: ({ minutes, words, days } = {}) => {
    const q = new URLSearchParams();
    if (minutes != null) q.set('minutes', String(minutes));
    if (words != null) q.set('words', String(words));
    if (days != null) q.set('days', String(days));
    const s = q.toString();
    return request('GET', `/roadmap/simulate${s ? `?${s}` : ''}`);
  },
  // `from = 'coach_chat'` khi sếp bấm áp dụng trên thẻ đề xuất trong chat (lịch sử ghi rõ nguồn).
  applyPace: (minutes, from) => request('POST', '/roadmap/pace', from ? { minutes, from } : { minutes }),
  // Chat với Coach: `ctx` là { screen, item_id?, kanji? } (coach-chat.js). Gửi câu hỏi thì lượt trả về
  // có thể còn `pending`; hỏi lại bằng chatTurn cho tới khi xong.
  chatThread: (ctx = {}, thread) => {
    const q = new URLSearchParams();
    for (const [k, v] of Object.entries(ctx)) if (v != null && v !== '') q.set(k, String(v));
    if (thread != null) q.set('thread', String(thread));
    const s = q.toString();
    return request('GET', `/coach/chat${s ? `?${s}` : ''}`);
  },
  chatAsk: (body) => request('POST', '/coach/chat', body),
  chatTurn: (id) => request('GET', `/coach/chat/turns/${id}`),
  finalizeRoadmap: () => request('POST', '/roadmap/finalize'),
  today: () => request('GET', '/today'),
  planExtra: () => request('POST', '/plan/extra'),
  probeAnswer: (id, body) => request('POST', `/probes/${id}/answer`, body),
  radar: () => request('GET', '/radar'),
  dismissRadarNotice: () => request('POST', '/radar/notice/dismiss'),
  approveReview: (id) => request('POST', `/plan/reviews/${id}/approve`),
  rejectReview: (id) => request('POST', `/plan/reviews/${id}/reject`),
  progress: () => request('GET', '/progress'),
  evidence: () => request('GET', '/progress/evidence'),
  progressDay: (day) => request('GET', `/progress/day/${enc(day)}`),
};
