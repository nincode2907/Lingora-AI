// Tô kết quả cho các phương án của một câu chọn đáp án (chọn nghĩa, bài ngữ pháp, đọc hiểu, câu dò).
// Dùng chung để câu trả lời sai LUÔN thấy được đáp án đúng.
//
// So khớp giống `check_choice` của máy chủ: bỏ khoảng trắng hai đầu, không phân biệt hoa thường.
// Máy chủ gửi `expected_list` (danh sách nghĩa) cho "chọn nghĩa"; máy chủ cũ chỉ có chuỗi `expected`
// nối các nghĩa bằng "; ", mà chính một nghĩa cũng có thể chứa "; " (như "mắc lỗi; làm sai"), nên
// khi không có danh sách thì so với cả chuỗi lẫn từng mảnh.

import { plainQuotes } from './text-decode.js';

export function normChoice(s) {
  // Dấu ngoặc «» / “” coi như nhau: chữ máy chủ đã đổi «» thành “” lúc hiển thị, phương án thì giữ nguyên văn.
  return String(s ?? '')
    .replace(/[\u00ab\u00bb“”]/g, '"')
    .trim()
    .toLowerCase();
}

/** Các đáp án được tính là đúng (đã chuẩn hoá). `fb`: `{ expected, expectedList }`. */
export function correctSet(fb) {
  const out = new Set();
  if (!fb) return out;
  const list = Array.isArray(fb.expectedList) ? fb.expectedList : [];
  for (const x of list) if (normChoice(x)) out.add(normChoice(x));
  const e = String(fb.expected ?? '');
  if (normChoice(e)) {
    out.add(normChoice(e));
    if (!list.length) for (const part of e.split(';')) if (normChoice(part)) out.add(normChoice(part));
  }
  return out;
}

/**
 * Dấu của từng phương án sau khi chấm: 'right' (đáp án đúng), 'wrong' (sếp chọn, chưa đúng), 'dim'
 * (không liên quan) hoặc '' (chưa chấm). `fb`: `{ correct, expected, expectedList, given }` hoặc null.
 *
 * Trả `{ marks, missing }`: `missing` là chữ đáp án đúng cần hiện thành một dòng riêng khi trả lời
 * sai mà không phương án nào khớp đáp án (dữ liệu lệch); ngược lại là ''.
 */
export function markChoices(options, fb) {
  const opts = options ?? [];
  if (!fb) return { marks: opts.map(() => ''), missing: '' };
  const ok = correctSet(fb);
  const given = normChoice(fb.given);
  const marks = opts.map((o) => {
    const n = normChoice(o);
    // "Tính là đúng" (sếp sửa kết quả): phương án đã chọn cũng là đúng.
    if (ok.has(n) || (fb.correct && n === given && given)) return 'right';
    if (!fb.correct && n === given && given) return 'wrong';
    return 'dim';
  });
  const anyRight = marks.includes('right');
  const shown = Array.isArray(fb.expectedList) && fb.expectedList.length ? fb.expectedList.join('; ') : String(fb.expected ?? '');
  // Chữ đáp án (danh sách đã lưu) có thể còn «»: đổi lúc hiển thị, như mọi chữ khác.
  return { marks, missing: !fb.correct && !anyRight ? plainQuotes(shown.trim()) : '' };
}
