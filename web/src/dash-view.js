// Hàm thuần cho phần trình bày của các màn tổng quan (Tiến bộ, Lộ trình, Nguồn dữ liệu):
// chia chiều cao cột biểu đồ, đếm ngược ngày thi, rút gọn ngày, tỉ lệ hoàn thành một chặng.
// Không tính số liệu nghiệp vụ (máy chủ tính); chỉ đổi số đã có sang dạng dễ vẽ. Kiểm bằng `node --test`.

/** 'YYYY-MM-DD' → 'DD/MM'; chuỗi lạ trả nguyên. */
export function shortDay(day) {
  const m = /^\d{4}-(\d{2})-(\d{2})$/.exec(day ?? '');
  return m ? `${m[2]}/${m[1]}` : (day ?? '');
}

/** 'YYYY-MM-DD' → 'DD/MM/YYYY'; rỗng thì «—». */
export function fullDay(day) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day ?? '');
  return m ? `${m[3]}/${m[2]}/${m[1]}` : '—';
}

/**
 * Chiều cao tương đối (0–1) của từng cột. Cột có giá trị luôn đủ cao để thấy (tối thiểu `floor`);
 * cột 0 thì 0 (khi vẽ có vạch nền riêng). Mọi giá trị đều 0 thì tất cả là 0.
 */
export function barRatios(points, floor = 0.06) {
  const max = Math.max(0, ...points.map((p) => p.solid));
  return points.map((p) => ({
    day: p.day,
    solid: p.solid,
    ratio: max === 0 || p.solid <= 0 ? 0 : Math.max(floor, p.solid / max),
  }));
}

/** Số ngày từ `today` đến `day` (cả hai 'YYYY-MM-DD'); đã qua thì âm; thiếu ngày thì null. */
export function daysUntil(day, today) {
  if (!day || !today) return null;
  const [y1, m1, d1] = today.split('-').map(Number);
  const [y2, m2, d2] = day.split('-').map(Number);
  const a = Date.UTC(y1, m1 - 1, d1);
  const b = Date.UTC(y2, m2 - 1, d2);
  if (Number.isNaN(a) || Number.isNaN(b)) return null;
  return Math.round((b - a) / 86_400_000);
}

/** Cụm chữ đếm ngược: «còn 37 ngày», «hôm nay», «đã qua 3 ngày». */
export function countdownText(days) {
  if (days === null || days === undefined) return '';
  if (days === 0) return 'hôm nay';
  return days > 0 ? `còn ${days} ngày` : `đã qua ${-days} ngày`;
}

/** Tỉ lệ (0–1) hoàn thành một chặng: tổng đã xong / tổng cần làm của từ, mẫu và chữ Hán. */
export function stageRatio(s) {
  const total = (s.words_total ?? 0) + (s.grammar_total ?? 0) + (s.kanji_total ?? 0);
  if (total <= 0) return s.done ? 1 : 0;
  const done = (s.words_done ?? 0) + (s.grammar_done ?? 0) + (s.kanji_done ?? 0);
  return Math.min(1, done / total);
}

/** Tỉ lệ 0–1 từ phần trăm 0–100 (kẹp), dùng cho `--p` của .progress. */
export function ratio(percent) {
  const n = Number(percent);
  if (!Number.isFinite(n)) return 0;
  return Math.min(1, Math.max(0, n / 100));
}

/** Tiêu đề hành trình theo mục tiêu (`goal` của /roadmap hoặc /goal): «Chinh phục JLPT N2». */
export function goalHeadline(goal) {
  if (!goal) return 'Lộ trình của bạn';
  if (goal.kind === 'jlpt') return goal.target_level ? `Chinh phục JLPT N${goal.target_level}` : 'Chinh phục JLPT';
  if (goal.kind === 'documents') return 'Đọc được tài liệu của bạn';
  return 'Học tiếng Nhật đều đặn';
}

/** Câu đếm ngược tới kỳ thi: «Còn 207 ngày đến kỳ thi»; thiếu ngày thì rỗng. */
export function examCountdown(days) {
  if (days === null || days === undefined) return '';
  if (days === 0) return 'Kỳ thi diễn ra hôm nay';
  return days > 0 ? `Còn ${days} ngày đến kỳ thi` : `Kỳ thi đã qua ${-days} ngày`;
}

/**
 * Thu gọn danh sách chặng cho dải hành trình: các chặng đã xong gộp thành một dòng, hiện chặng đang ở
 * cộng `ahead` chặng kế, phần còn lại gộp «và N chặng nữa». `expanded` thì trả đủ.
 * Trả { doneHidden, items, laterHidden }.
 */
export function journeyView(stages, expanded = false, ahead = 2) {
  if (expanded) return { doneHidden: 0, items: stages, laterHidden: 0 };
  const cur = stages.findIndex((s) => s.current);
  const start = cur >= 0 ? cur : stages.findIndex((s) => !s.done);
  if (start < 0) return { doneHidden: stages.length, items: [], laterHidden: 0 };
  const end = start + 1 + ahead;
  return {
    doneHidden: stages.slice(0, start).filter((s) => s.done).length,
    items: stages.slice(start, end),
    laterHidden: Math.max(0, stages.length - end),
  };
}

/** Đã có dấu vết học thật chưa (phút, lượt trả lời, mục vững, chuỗi ngày): người mới thì false. */
export function hasActivity(progress, rhythm) {
  const p = progress ?? {};
  return (
    (p.total_minutes ?? 0) > 0 ||
    (p.solid_now ?? 0) > 0 ||
    (p.tabs ?? []).some((t) => (t.answers ?? 0) > 0 || (t.minutes ?? 0) > 0) ||
    (rhythm?.streak?.best ?? 0) > 0
  );
}

/**
 * Câu mở đầu trang Tiến bộ từ số thật. Người mới: lời mời bắt đầu; 7 ngày qua không học: nhắc nhẹ;
 * còn lại: «7 ngày qua bạn học N/7 ngày» (kèm chuỗi ngày nếu từ 2 ngày trở lên).
 */
export function storyHeadline(progress, rhythm) {
  if (!hasActivity(progress, rhythm)) return 'Buổi học đầu tiên sẽ bắt đầu ghi nhận tiến bộ ở đây';
  const week = (progress.tabs ?? []).find((t) => t.key === '7d');
  const days = week?.days_studied ?? 0;
  if (days === 0) return '7 ngày qua bạn chưa học. Một buổi 5 phút là đủ để quay lại nhịp';
  const streak = rhythm?.streak?.current ?? 0;
  return `7 ngày qua bạn học ${days}/7 ngày${streak >= 2 ? `, đang giữ chuỗi ${streak} ngày` : ''}`;
}

/** Số tiếng Việt kèm dấu cộng khi dương: 34 → «+34», 0 → «0», -2 → «-2». */
export function signed(n) {
  const v = Number(n) || 0;
  return v > 0 ? `+${v}` : String(v);
}

// Các mốc «kiến thức đã vững» của máy chủ (motivation/achievement.rs SOLID_STEPS): chỉ dùng để chỉ ra
// mốc kế tiếp, không tính số mới.
const SOLID_STEPS = [10, 50, 100, 250, 500, 1000];

/** Mốc «đã vững» kế tiếp cao hơn `n` và số mục còn thiếu; hết mốc thì null. */
export function nextSolidStep(n) {
  const have = Math.max(0, Number(n) || 0);
  const target = SOLID_STEPS.find((s) => s > have);
  return target ? { target, left: target - have, ratio: have / target } : null;
}

/**
 * Đường và vùng tô cho biểu đồ tích luỹ, trong hệ 0–100 (x trái→phải, y từ trên xuống).
 * Trả { line, area, last: {x, y} }; không có điểm hoặc toàn 0 thì null. `pad` chừa mép trên.
 */
export function areaPath(points, pad = 6) {
  const max = Math.max(0, ...points.map((p) => p.solid));
  if (points.length < 2 || max === 0) return null;
  const xy = points.map((p, i) => [
    (i / (points.length - 1)) * 100,
    pad + (1 - p.solid / max) * (100 - pad),
  ]);
  const f = (n) => Math.round(n * 100) / 100;
  const line = xy.map(([x, y], i) => `${i ? 'L' : 'M'}${f(x)},${f(y)}`).join(' ');
  const last = xy[xy.length - 1];
  return { line, area: `${line} L100,100 L0,100 Z`, last: { x: f(last[0]), y: f(last[1]) } };
}
