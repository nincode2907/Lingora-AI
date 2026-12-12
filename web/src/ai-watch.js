// Theo dõi việc AI chạy nền để màn hình tự cập nhật khi Lingora Coach soạn xong, không cần tải lại trang.
// App hỏi `/ai/jobs` (chỉ đọc, không gọi AI): còn việc đang chạy thì hỏi dày, hết việc thì hỏi thưa. Có việc
// vừa xong thì phát sự kiện `lingora:ai-done`; các màn nghe sự kiện tự tải lại dữ liệu đã lưu, và phần vừa
// đổi nháy nhẹ một lần (`[data-ai-fresh]` + `.ai-fresh` trong app.css).
//
// Phần thuần (`activeCount`, `freshDone`, `doneMessage`) test bằng `node --test`.

export const EVENT = 'lingora:ai-done';
/** Còn việc đang chạy: hỏi mỗi chừng này. */
export const FAST_MS = 4000;
/** Không còn việc: hỏi thưa (việc mới có thể được xếp từ màn khác, từ sự kiện ở máy chủ). */
export const SLOW_MS = 30000;
/** Hai thông báo «vừa soạn xong» cách nhau ít nhất chừng này (không thông báo dồn dập). */
export const TOAST_GAP_MS = 20000;
/** Kênh chia kết quả `/ai/jobs` giữa các tab của app. */
const CHANNEL = 'lingora:ai-jobs';

// Việc đáng báo cho sếp, theo thứ tự ưu tiên (nhiều việc xong cùng lúc thì chỉ báo việc đứng đầu, không
// báo dồn dập). Lời nói rõ cái gì đã sẵn sàng, không nói chuyện kỹ thuật như “việc AI đã xong”. Việc soạn
// trước nghĩa, ví dụ (enrich, gloss) và câu trả lời chat chỉ cập nhật lặng lẽ.
const NOTES = [
  ['grammar_lesson', (c, s) => ({ title: `${c} đã chuẩn bị xong bài học`, text: s ? `Bài ngữ pháp ${s} đã sẵn sàng.` : 'Bài giảng ngữ pháp mới đã sẵn sàng.' })],
  ['coach_daily', (c) => ({ title: `${c} đã viết lời nhắn hôm nay`, text: 'Xem ở màn Hôm nay.' })],
  ['coach_session', (c) => ({ title: `${c} đã nhận xét buổi học vừa rồi`, text: 'Xem ở màn Hôm nay hoặc Coach.' })],
  ['reading_passage', (c) => ({ title: `${c} đã soạn xong bài đọc`, text: 'Bài đọc mới đã sẵn sàng.' })],
  ['plan_review', (c) => ({ title: `${c} có đề xuất cho lộ trình`, text: 'Xem và duyệt ở màn Lộ trình.' })],
  ['coach_weekly', (c) => ({ title: `${c} đã tổng kết tuần`, text: 'Xem ở màn Tiến bộ.' })],
  ['coach_goal', (c) => ({ title: `${c} đã có nhận định cho mục tiêu mới`, text: 'Xem ở màn Coach.' })],
  ['coach_pace', (c) => ({ title: `${c} đã so sánh xong các nhịp học`, text: 'Xem ở Lộ trình, tab Chiến lược.' })],
  ['path_units', (c) => ({ title: `${c} đã sắp xếp các Unit sắp tới`, text: 'Xem ở màn Lộ trình.' })],
  ['progress_evidence', (c) => ({ title: `${c} đã cập nhật bằng chứng tiến bộ`, text: 'Xem ở màn Tiến bộ.' })],
];

/** Số việc đang chạy thật: đang chạy, hoặc chờ mà chưa lỗi (việc chờ thử lại sau lỗi không tính). */
export function activeCount(jobs) {
  return (jobs?.recent ?? []).filter((j) => j.status === 'running' || (j.status === 'pending' && !j.error)).length;
}

/** Việc vừa xong sau mốc `since` (ISO), mới trước. `since` rỗng: chưa có mốc, không tính việc nào. */
export function freshDone(jobs, since) {
  if (!since) return [];
  return (jobs?.recent ?? []).filter((j) => j.status === 'done' && j.finished_at && j.finished_at > since);
}

/** Mốc mới: thời điểm xong muộn nhất trong danh sách (giữ mốc cũ nếu không có gì mới hơn). */
export function latestFinish(jobs, since = '') {
  let out = since;
  for (const j of jobs?.recent ?? []) if (j.finished_at && j.finished_at > out) out = j.finished_at;
  return out;
}

/**
 * Thông báo cho các việc vừa xong: `{ title, text }` của việc đáng báo nhất, `null` khi không có việc nào
 * đáng báo. `subject` của việc (tên mục, do máy chủ điền) làm lời cụ thể hơn.
 */
export function doneMessage(list, coach = 'Lingora Coach') {
  for (const [kind, note] of NOTES) {
    const hit = (list ?? []).find((j) => j.kind === kind);
    if (hit) return note(coach, hit.subject ?? '');
  }
  return null;
}

// ---------------------------------------------------------------------------------------------
// Phần chạy trong trình duyệt.

/** Nghe sự kiện «AI vừa xong»; trả hàm gỡ (dùng trong `onMount`). */
export function onAiDone(fn) {
  const h = (e) => fn(e.detail ?? {});
  window.addEventListener(EVENT, h);
  return () => window.removeEventListener(EVENT, h);
}

/** Nháy nhẹ các phần có `data-ai-fresh` sau khi màn vừa nhận dữ liệu mới (đợi một khung hình để DOM dựng xong). */
export function flashFresh(root = document) {
  requestAnimationFrame(() => {
    for (const el of root.querySelectorAll('[data-ai-fresh]')) {
      el.classList.remove('ai-fresh');
      void el.offsetWidth;
      el.classList.add('ai-fresh');
      setTimeout(() => el.classList.remove('ai-fresh'), 1800);
    }
  });
}

/**
 * Bắt đầu theo dõi. `fetchJobs()` trả kết quả `/ai/jobs`; `onJobs(jobs)` nhận mỗi lần hỏi (để App đếm việc
 * lỗi); `onToast(text)` nhận câu thông báo. Trả `{ stop, poke }`: `poke()` hỏi ngay (đổi màn, quay lại app).
 */
export function startAiWatch({ fetchJobs, onJobs, onToast, coach }) {
  let since = '';
  let timer = 0;
  let stopped = false;
  let lastToast = 0;
  let busy = false;
  // Mở app ở nhiều tab: tab nào vừa hỏi thì chia kết quả cho các tab khác, các tab đó dời lần hỏi của
  // mình, nên cả máy chỉ hỏi một nhịp.
  const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel(CHANNEL) : null;

  function schedule(delay) {
    clearTimeout(timer);
    if (!stopped && document.visibilityState !== 'hidden') timer = setTimeout(tick, delay);
  }

  /** Xử lý một lần kết quả (tự hỏi hay tab khác chia); trả khoảng chờ tới lần hỏi sau. */
  function handle(jobs) {
    onJobs?.(jobs);
    const fresh = freshDone(jobs, since);
    since = latestFinish(jobs, since) || new Date().toISOString();
    if (fresh.length) {
      window.dispatchEvent(new CustomEvent(EVENT, { detail: { kinds: [...new Set(fresh.map((j) => j.kind))] } }));
      const note = doneMessage(fresh, coach);
      if (note && document.visibilityState !== 'hidden' && Date.now() - lastToast > TOAST_GAP_MS) {
        lastToast = Date.now();
        onToast?.(note);
      }
    }
    return jobs?.enabled !== false && activeCount(jobs) > 0 ? FAST_MS : SLOW_MS;
  }

  async function tick() {
    if (stopped || busy) return;
    busy = true;
    clearTimeout(timer);
    let delay = SLOW_MS;
    try {
      const jobs = await fetchJobs();
      channel?.postMessage({ jobs });
      delay = handle(jobs);
    } catch {
      // Không hỏi được (máy chủ đang khởi động): thử lại sau, không báo lỗi.
    } finally {
      busy = false;
    }
    schedule(delay);
  }

  if (channel) {
    channel.onmessage = (e) => {
      if (stopped || busy || !e.data?.jobs) return;
      schedule(handle(e.data.jobs));
    };
  }

  const onVisible = () => {
    if (document.visibilityState === 'visible') tick();
  };
  document.addEventListener('visibilitychange', onVisible);
  tick();
  return {
    poke: tick,
    stop() {
      stopped = true;
      clearTimeout(timer);
      channel?.close();
      document.removeEventListener('visibilitychange', onVisible);
    },
  };
}
