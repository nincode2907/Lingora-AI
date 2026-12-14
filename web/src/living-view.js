// Living Roadmap (nhanxet 14/12/2026 vòng sau, mục 2): thẻ «Lộ trình vừa được cập nhật» từ
// `forecast_change` của máy chủ. Máy chủ đã soạn câu (không quy nguyên nhân); ở đây chỉ dựng nhãn.

/** dd/mm/yyyy từ ngày ISO `yyyy-mm-dd` (không đổi múi giờ). */
export function dayVi(iso) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(iso ?? ''));
  return m ? `${m[3]}/${m[2]}/${m[1]}` : '';
}

/**
 * Thẻ của thay đổi dự báo; `null` khi không có thay đổi đáng kể.
 * Trả `{ tone, eyebrow, title, previous, current, message, notes, caveat, line }`; `line` là câu ngắn cho
 * màn Hôm nay (chỉ một câu, tránh biến việc học thành cuộc đua rút ngắn ngày).
 */
export function forecastCard(change) {
  if (!change || !change.days) return null;
  const earlier = change.direction === 'earlier';
  return {
    tone: earlier ? 'good' : 'neutral',
    eyebrow: 'Lộ trình vừa được cập nhật',
    title: change.title,
    previous: dayVi(change.previous),
    current: dayVi(change.current),
    message: change.message ?? '',
    // Thẻ đã vẽ hai ngày nên chỉ hiện các câu đi kèm (máy chủ cũ không có `notes`: dùng cả câu).
    notes: Array.isArray(change.notes) ? change.notes : change.message ? [change.message] : [],
    caveat: change.caveat ?? '',
    line: `Ngày dự kiến đạt mục tiêu ${earlier ? 'sớm hơn' : 'muộn hơn'} ${change.days} ngày: ${dayVi(change.current)}.`,
  };
}
