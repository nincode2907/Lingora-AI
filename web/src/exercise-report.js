// «Bài này có vấn đề?» (nhanxet 14/12/2026 vòng sau, mục 5 và 8): lời xác nhận sau khi máy chủ gỡ bài.
// Chỉ nêu việc máy chủ thật sự đã làm (theo kết quả trả về), giọng Coach: xưng «em», gọi «sếp».

/** Độ dài tối đa của lý do (như máy chủ). */
export const MAX_REPORT_REASON = 300;

/**
 * Các dòng xác nhận từ kết quả `POST /logs/{id}/report`:
 * `{ voided, rescheduled, replayed, mistake_withdrawn, refill_queued, insights_invalidated }`.
 * Trả `{ title, lines }`.
 */
export function reportSummary(out) {
  if (!out) return { title: '', lines: [] };
  if (!out.voided) {
    return { title: 'Bài này đã được báo trước đó.', lines: ['Kết quả của câu này đã không còn tính vào đánh giá.'] };
  }
  const lines = ['Đã loại kết quả câu này khỏi đánh giá (lượt gốc vẫn lưu để truy vết).'];
  if (out.rescheduled) {
    const n = Number(out.replayed) || 0;
    lines.push(
      n > 0
        ? `Đã xếp lại lịch ôn của thẻ từ các lượt hợp lệ, tính lại ${n} lượt sau câu này.`
        : 'Đã đưa lịch ôn của thẻ về như trước câu này.',
    );
  }
  if (out.mistake_withdrawn) lines.push('Đã rút câu sai khỏi hồ sơ lỗi.');
  if (out.insights_invalidated > 0) {
    lines.push(`Em đã bỏ ${out.insights_invalidated} nhận định dựa trên lượt này.`);
  }
  lines.push('Đã gỡ bài này khỏi các buổi học sau.');
  if (out.refill_queued) lines.push('Em đang soạn bài thay thế ở nền.');
  lines.push('Thời gian sếp đã học vẫn được tính.');
  return { title: 'Cảm ơn sếp đã báo, em đã xử lý bài này.', lines };
}

/** Lý do hợp lệ để gửi (cắt khoảng trắng; dài quá thì báo lỗi). */
export function reasonError(reason) {
  return String(reason ?? '').trim().length > MAX_REPORT_REASON
    ? `Lý do dài quá ${MAX_REPORT_REASON} ký tự.`
    : '';
}
