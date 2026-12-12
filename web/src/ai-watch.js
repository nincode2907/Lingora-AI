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

// Việc đáng báo cho sếp; việc soạn trước nghĩa/ví dụ (enrich, gloss) chỉ cập nhật lặng lẽ.
const TOAST_KINDS = {
  coach_daily: 'lời nhắn hôm nay',
  coach_session: 'nhận xét sau buổi học',
  coach_weekly: 'tổng kết tuần',
  coach_pace: 'so sánh các phương án nhịp học',
  coach_goal: 'nhận định cho mục tiêu mới',
  plan_review: 'nhận xét về lộ trình',
  progress_evidence: 'bằng chứng tiến bộ',
  path_units: 'các Unit của lộ trình',
  grammar_lesson: 'bài giảng ngữ pháp',
  reading_passage: 'bài đọc mới',
};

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

/** Câu thông báo cho các việc vừa xong; `''` khi không có việc nào đáng báo. */
export function doneMessage(list, coach = 'Lingora Coach') {
  // Câu trả lời chat có khung chat riêng, không báo thêm.
  const named = (k) => TOAST_KINDS[k] ?? (k?.startsWith('coach_') && !k.startsWith('coach_chat') ? 'nhận định mới' : null);
  const names = [...new Set(list.map((j) => named(j.kind)).filter(Boolean))];
  if (!names.length) return '';
  const what = names.length > 2 ? `${names.slice(0, 2).join(', ')} và việc khác` : names.join(' và ');
  return `${coach} vừa soạn xong ${what}. Màn hình đã cập nhật.`;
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

  async function tick() {
    if (stopped || busy) return;
    busy = true;
    clearTimeout(timer);
    let delay = SLOW_MS;
    try {
      const jobs = await fetchJobs();
      onJobs?.(jobs);
      const fresh = freshDone(jobs, since);
      since = latestFinish(jobs, since) || new Date().toISOString();
      if (fresh.length) {
        window.dispatchEvent(new CustomEvent(EVENT, { detail: { kinds: [...new Set(fresh.map((j) => j.kind))] } }));
        const text = doneMessage(fresh, coach);
        if (text && Date.now() - lastToast > TOAST_GAP_MS) {
          lastToast = Date.now();
          onToast?.(text);
        }
      }
      if (jobs?.enabled !== false && activeCount(jobs) > 0) delay = FAST_MS;
    } catch {
      // Không hỏi được (máy chủ đang khởi động): thử lại sau, không báo lỗi.
    } finally {
      busy = false;
    }
    if (!stopped && document.visibilityState !== 'hidden') timer = setTimeout(tick, delay);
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
      document.removeEventListener('visibilitychange', onVisible);
    },
  };
}
