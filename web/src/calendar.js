// Lịch ô màu (Mốc 5): máy chủ trả danh sách ngày liên tiếp, mỗi ngày có mức
// (none, rhythm, studied, goal, extra). Ở đây xếp thành các hàng tuần Thứ Hai → Chủ nhật.

export const LEVEL_LABELS = {
  none: 'Nghỉ',
  rhythm: 'Giữ nhịp',
  studied: 'Có học',
  goal: 'Đạt mục tiêu',
  extra: 'Học thêm',
};

/** Thứ trong tuần của 'YYYY-MM-DD', 0 = Thứ Hai … 6 = Chủ nhật (không phụ thuộc múi giờ máy). */
export function weekdayIndex(day) {
  const [y, m, d] = day.split('-').map(Number);
  const js = new Date(Date.UTC(y, m - 1, d)).getUTCDay(); // 0 = Chủ nhật
  return (js + 6) % 7;
}

/**
 * Xếp ngày vào các hàng tuần. Ô trống (null) đệm đầu và cuối để cột luôn khớp thứ.
 * Trả mảng các tuần, mỗi tuần đúng 7 phần tử.
 */
export function weeks(days) {
  const rows = [];
  let row = [];
  days.forEach((d, i) => {
    if (i === 0) row = Array(weekdayIndex(d.day)).fill(null);
    row.push(d);
    if (row.length === 7) {
      rows.push(row);
      row = [];
    }
  });
  if (row.length) {
    while (row.length < 7) row.push(null);
    rows.push(row);
  }
  return rows;
}

/** Độ đều đặn dạng «X/28 ngày». */
export function regularityText(rhythm) {
  if (!rhythm) return '';
  return `${rhythm.regular_days}/${rhythm.window_days} ngày`;
}

/** Mô tả một ô cho người đọc màn hình: «2026-12-08 · Đạt mục tiêu · 12 phút». */
export function cellTitle(d) {
  const label = LEVEL_LABELS[d.level] ?? d.level;
  const minutes = d.minutes > 0 ? ` · ${d.minutes} phút` : '';
  return `${d.day} · ${label}${minutes}`;
}
