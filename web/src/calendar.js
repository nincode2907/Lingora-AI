// Lịch ô màu (Mốc 5): máy chủ trả danh sách ngày liên tiếp, mỗi ngày có mức
// (none, rhythm, studied, goal, extra) và vai trò với chuỗi (`streak`: counted, rest, missed,
// before_start, pending). Ở đây xếp thành các hàng tuần Thứ Hai → Chủ nhật. Ngày không học được
// phân biệt: ngày nghỉ của tuần (chuỗi vẫn giữ), ngày không học (không được tha), trước ngày bắt đầu.

export const LEVEL_LABELS = {
  none: 'Không học',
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

export const STREAK_LABELS = {
  rest: 'Nghỉ (chuỗi vẫn giữ)',
  missed: 'Không học',
  before_start: 'Chưa bắt đầu',
  pending: 'Hôm nay, chưa xong',
};

/** Chú thích lịch: các mức học, rồi ba kiểu ngày không được tính. */
export const LEGEND = [
  { key: 'goal', label: LEVEL_LABELS.goal },
  { key: 'extra', label: LEVEL_LABELS.extra },
  { key: 'studied', label: LEVEL_LABELS.studied },
  { key: 'rhythm', label: LEVEL_LABELS.rhythm },
  { key: 'rest', label: STREAK_LABELS.rest },
  { key: 'missed', label: STREAK_LABELS.missed },
  { key: 'before', label: STREAK_LABELS.before_start },
];

/** Nhãn của một ô: mức học; ngày không học thì theo vai trò với chuỗi. */
export function cellLabel(d) {
  if (d.level === 'none') {
    return STREAK_LABELS[d.streak] ?? LEVEL_LABELS.none;
  }
  const label = LEVEL_LABELS[d.level] ?? d.level;
  return d.streak === 'rest' ? `${label} · ngày nghỉ của tuần (chuỗi vẫn giữ)` : label;
}

/** Lớp CSS của một ô: mức học; ngày không học thì rest / missed / before / none (hôm nay chưa xong). */
export function cellClass(d) {
  if (d.level !== 'none') return d.level;
  if (d.streak === 'rest') return 'rest';
  if (d.streak === 'missed') return 'missed';
  if (d.streak === 'before_start') return 'before';
  return 'none';
}

/** Mô tả một ô cho người đọc màn hình: «2026-12-08 · Đạt mục tiêu · 12 phút». */
export function cellTitle(d) {
  const minutes = d.minutes > 0 ? ` · ${d.minutes} phút` : '';
  return `${d.day} · ${cellLabel(d)}${minutes}`;
}
