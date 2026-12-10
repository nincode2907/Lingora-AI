// Phần trình bày của màn Hôm nay: chọn lời hero và hành động chính theo trạng thái trong ngày,
// dựng danh sách «Kế hoạch hôm nay», dòng mục tiêu. Không tính số liệu nghiệp vụ (máy chủ tính;
// `levels`, `blocks`, `minutes_left` đều lấy từ /today). Kiểm bằng `node --test`.

import { daysUntil, examCountdown } from './dash-view.js';

/** Tên gọn của mục tiêu: «JLPT N2». */
export function goalName(goal) {
  if (!goal) return '';
  if (goal.kind === 'jlpt') return goal.target_level ? `JLPT N${goal.target_level}` : 'JLPT';
  if (goal.kind === 'documents') return 'Đọc tài liệu';
  return 'Học đều mỗi ngày';
}

/** «DD/MM/YYYY» từ 'YYYY-MM-DD'; sai dạng thì rỗng. */
function vnDate(day) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day ?? '');
  return m ? `${m[3]}/${m[2]}/${m[1]}` : '';
}

/**
 * Dòng mục tiêu gọn: { name, countdown, examDate }. `countdown` rỗng nếu không có ngày thi.
 * `today` là 'YYYY-MM-DD' theo giờ máy.
 */
export function goalLine(goal, today) {
  if (!goal) return null;
  const days = goal.exam_date ? daysUntil(goal.exam_date, today) : null;
  return { name: goalName(goal), countdown: examCountdown(days), examDate: vnDate(goal.exam_date) };
}

const isDueBlock = (b) => b.key === 'review' || b.key === 'gaps';

/** Số thẻ còn lại của một khối. */
export function left(b) {
  return Math.max(0, (b.total ?? 0) - (b.done_count ?? 0));
}

/** Khối ôn đến hạn / lấp lỗ hổng còn việc (đầu tiên), nếu có. */
export function dueBlock(today) {
  return (today?.blocks ?? []).find((b) => isDueBlock(b) && !b.done) ?? null;
}

/** Khối học mới còn việc, nếu có. */
export function newBlock(today) {
  return (today?.blocks ?? []).find((b) => b.key === 'new' && !b.done) ?? null;
}

/**
 * Lời hero và hành động chính.
 * - chưa xong buổi 5 phút: «Chỉ 5 phút thôi.» → Bắt đầu (Quick);
 * - đã xong 5 phút, còn việc trong kế hoạch: nói còn gì, nút chính là ôn thẻ đến hạn / học mới;
 * - đã đạt mục tiêu: «Hôm nay đã đủ.», nút chính là học thêm 5 phút.
 * Trả { key, title, sub, primary: {label, href}, secondary: {label, href}|null, meta }.
 */
export function heroOf(today, goal) {
  const name = goalName(goal);
  const quick = { label: 'Bắt đầu học', href: '#/quick' };
  const levels = today?.levels ?? {};
  if (levels.goal) {
    return {
      key: 'goal',
      title: 'Hôm nay đã đủ.',
      sub: 'Sếp đã đạt mục tiêu hôm nay. Dừng tại đây cũng là một thành công.',
      primary: { label: 'Học thêm 5 phút', href: '#/quick' },
      secondary: null,
      meta: '',
    };
  }
  if (levels.rhythm) {
    const due = dueBlock(today);
    const fresh = newBlock(today);
    const mins = today?.minutes_left > 0 ? ` Còn khoảng ${today.minutes_left} phút để đạt mục tiêu hôm nay.` : '';
    if (due) {
      return {
        key: 'continue-due',
        title: 'Đã xong 5 phút hôm nay.',
        sub: `Muốn đi tiếp?${mins || ' Còn thẻ đến hạn đang chờ sếp.'}`,
        primary: { label: `Ôn ${left(due)} thẻ đến hạn`, href: due.link || '#/review' },
        secondary: { label: 'Học thêm 5 phút', href: '#/quick' },
        meta: '',
      };
    }
    if (fresh) {
      return {
        key: 'continue-new',
        title: 'Đã xong 5 phút hôm nay.',
        sub: `Muốn đi tiếp?${mins || ' Còn bài mới trong kế hoạch.'}`,
        primary: { label: `Học ${left(fresh)} thẻ mới`, href: fresh.link || '#/review' },
        secondary: { label: 'Học thêm 5 phút', href: '#/quick' },
        meta: '',
      };
    }
    return {
      key: 'done-quick',
      title: 'Đã xong 5 phút hôm nay.',
      sub: 'Thêm một bước tiến. Muốn học tiếp thì cứ bắt đầu thêm 5 phút nữa.',
      primary: { label: 'Học thêm 5 phút', href: '#/quick' },
      secondary: null,
      meta: '',
    };
  }
  return {
    key: 'start',
    title: 'Chỉ 5 phút thôi.',
    sub: name ? `Mỗi ngày một chút để tới ${name}. Câu đã soạn sẵn, vào là học ngay.` : 'Chưa đặt mục tiêu cũng không sao: học thử 5 phút trước.',
    primary: quick,
    secondary: null,
    meta: 'Làm tới đâu lưu tới đó, dừng lúc nào cũng được.',
  };
}

/**
 * Các hàng của «Kế hoạch hôm nay»: buổi 5 phút trước, rồi từng khối của máy chủ với số thẻ thật.
 * Mỗi hàng { key, title, meta, done, href, optional }.
 */
export function planRows(today) {
  if (!today) return [];
  const rows = [
    {
      key: 'quick',
      title: 'Lingora Quick · 5 phút',
      meta: today.levels?.rhythm ? 'Đã xong' : 'Câu soạn sẵn, vào là học',
      done: Boolean(today.levels?.rhythm),
      href: '#/quick',
      optional: false,
    },
  ];
  for (const b of today.blocks ?? []) {
    const parts = [];
    if (b.key === 'reading') parts.push(b.done ? 'Đã đọc' : 'Một bài ngắn');
    else if (b.done) parts.push(`Xong ${b.total} thẻ`);
    else parts.push(b.done_count > 0 ? `Đã làm ${b.done_count}/${b.total} thẻ` : `${b.total} thẻ`);
    if (!b.done && b.minutes > 0) parts.push(`khoảng ${b.minutes} phút`);
    if (!b.required && !b.done) parts.push('không bắt buộc');
    rows.push({ key: b.key, title: b.title, meta: parts.join(' · '), done: Boolean(b.done), href: b.link, optional: !b.required });
  }
  return rows;
}

/** Dòng dưới danh sách kế hoạch, nói thật còn bao nhiêu phút; rỗng khi không có gì để nói. */
export function planHint(today) {
  if (!today) return '';
  if (today.levels?.goal) return 'Đã đạt mục tiêu hôm nay.';
  if (today.minutes_left > 0) return `Còn khoảng ${today.minutes_left} phút để đạt mục tiêu hôm nay.`;
  return '';
}
