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
