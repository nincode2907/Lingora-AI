// Thanh mục tiêu ngày (Mốc 5): ba mức. «Giữ nhịp» = xong một buổi 5 phút; «đạt mục tiêu» = xong
// các khối bắt buộc của hôm nay; «học thêm» = đã bấm học thêm ngoài mục tiêu. Máy chủ tính
// `fill_percent` và `levels`; ở đây chỉ chọn nhãn, màu và câu nhắc để hiển thị.

export const LEVELS = {
  none: { label: 'Chưa học', tone: 'none' },
  rhythm: { label: 'Giữ nhịp', tone: 'rhythm' },
  studied: { label: 'Đã học', tone: 'studied' },
  goal: { label: 'Đạt mục tiêu', tone: 'goal' },
  extra: { label: 'Học thêm', tone: 'extra' },
};

/** Mức cao nhất của ngày từ `levels` của máy chủ ({ studied, rhythm, goal }) và cờ học thêm. */
export function dayLevel(levels, extra = false) {
  if (!levels) return 'none';
  if (levels.goal) return extra ? 'extra' : 'goal';
  if (levels.studied) return 'studied';
  if (levels.rhythm) return 'rhythm';
  return 'none';
}

/** Phần trăm đã đầy, kẹp trong 0–100 (máy chủ trả số nguyên, nhưng không tin mù). */
export function clampPercent(n) {
  const v = Number(n);
  if (!Number.isFinite(v)) return 0;
  return Math.max(0, Math.min(100, Math.round(v)));
}

/** Câu nhắc dưới thanh: nói rõ còn bao nhiêu phút, hoặc đã xong. */
export function goalHint(today) {
  if (!today) return '';
  if (!today.has_goal) return 'Chưa chọn mục tiêu: dùng luật cũ (từ N5 mỗi ngày).';
  if (today.levels?.goal) return 'Đã đạt mục tiêu hôm nay. Muốn thì bấm “Học thêm”.';
  if (today.minutes_left > 0) return `Còn khoảng ${today.minutes_left} phút để đạt mục tiêu hôm nay.`;
  return 'Gần xong rồi.';
}
