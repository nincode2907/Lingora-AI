// Bước mở đầu của màn khảo sát, tách khỏi giao diện để kiểm được bằng `node --test`.
//
// Dựa vào `GET /goal`:
//   - chưa có mục tiêu: khảo sát lần đầu, bắt đầu ở form (sau đó là bài dò rồi chốt lộ trình);
//   - có mục tiêu mà lộ trình chưa chốt (`survey_pending`, ví dụ tải lại trang giữa bài dò): vẫn là
//     khảo sát lần đầu. Đã nộp bài dò thì sang bước kết quả để «Lập lộ trình»; chưa thì về form (điền
//     sẵn) để làm bài dò, không bỏ qua bài dò;
//   - lộ trình đã chốt: đổi mục tiêu (bắt buộc ghi lý do, không có bài dò).

export const MODE_FIRST = 'first';
export const MODE_CHANGE = 'change';

/** `{ mode, step }` mở đầu theo dữ liệu `/goal`. */
export function startState(meta) {
  if (!meta?.goal) return { mode: MODE_FIRST, step: 'form' };
  if (meta.survey_pending) {
    return { mode: MODE_FIRST, step: meta.placement_done ? 'result' : 'form' };
  }
  return { mode: MODE_CHANGE, step: 'form' };
}

/** Ngày hôm nay theo giờ của máy, dạng 'YYYY-MM-DD' (giá trị `min` của ô ngày thi). */
export function localToday(now = new Date()) {
  const p = (n) => String(n).padStart(2, '0');
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

/**
 * Ngày sớm nhất được chọn làm ngày thi: hôm nay; mục tiêu hiện hành đã có ngày thi đã qua thì cho
 * giữ nguyên ngày đó (máy chủ chỉ nhận ngày đã qua khi không đổi).
 */
export function examMin(currentExam, today) {
  return currentExam && currentExam < today ? currentExam : today;
}
