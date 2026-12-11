// Số liệu và lời cho thẻ tổng kết cuối buổi (StudyDone). Chỉ đổi dữ liệu máy chủ đã tính sang dạng
// hiển thị; không bịa số. Kiểm bằng `node --test`.

import { weekdayIndex } from './calendar.js';

/** Các nhãn «phút» thật: máy chủ làm tròn lên, buổi có học thì ít nhất 1 phút. */
export function minutesText(m) {
  return Number.isFinite(m) && m > 0 ? `${m} phút` : 'chưa đến 1 phút';
}

/**
 * Lời và số của thẻ tổng kết Lingora Quick từ `GET /quick/{id}`.
 * `summary` rỗng (chưa lấy được) thì chỉ còn tiêu đề, không có số.
 */
export function quickDone(summary, answered = 0) {
  if (!summary) {
    return { title: 'Thêm một bước tiến.', sub: answered > 0 ? `Hôm nay sếp đã trả lời ${answered} câu.` : '', stats: [] };
  }
  // Chưa đạt mục tiêu ngày thì chỉ là xong buổi này, không nói «xong hôm nay» (máy chủ cũ không gửi cờ).
  const open = summary.goal_reached === false;
  return {
    title: open ? 'Xong buổi học' : 'Thêm một bước tiến.',
    sub: open ? `Buổi này · ${minutesText(summary.minutes)}.` : `Xong buổi hôm nay · ${minutesText(summary.minutes)}.`,
    stats: [
      { value: summary.minutes, unit: 'phút', label: 'Đã học' },
      { value: summary.cards_reviewed, unit: 'thẻ', label: 'Đã ôn' },
      { value: summary.new_items, unit: 'mục', label: 'Mục mới', plus: true },
    ],
  };
}

/**
 * Dải 7 ô của tuần này (Thứ Hai → Chủ nhật) từ `progress.rhythm.calendar` (danh sách ngày liên tiếp,
 * ngày cuối là hôm nay). Ô «on» là ngày có học (mức khác «none»); ngày chưa tới là `future`.
 * Trả { segments, studied } hoặc null khi không có lịch.
 */
export function weekBar(calendar) {
  if (!Array.isArray(calendar) || calendar.length === 0) return null;
  const today = calendar[calendar.length - 1];
  const idx = weekdayIndex(today.day);
  const mine = calendar.slice(Math.max(0, calendar.length - 1 - idx));
  const segments = [];
  for (let i = 0; i < 7; i++) {
    // `mine` kết thúc ở hôm nay (chỉ số idx của tuần); phần sau hôm nay là ngày chưa tới.
    if (i <= idx) {
      const day = mine[i - (idx - (mine.length - 1))];
      segments.push({ day: day?.day ?? null, on: Boolean(day) && day.level !== 'none', future: false, today: i === idx });
    } else {
      segments.push({ day: null, on: false, future: true, today: false });
    }
  }
  return { segments, studied: segments.filter((s) => s.on).length };
}
