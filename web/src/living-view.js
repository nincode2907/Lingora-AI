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

/** Ngày giữa hai ngày ISO (không đổi múi giờ). */
function dayIndex(iso) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(iso ?? ''));
  return m ? Math.round(Date.UTC(+m[1], +m[2] - 1, +m[3]) / 86400000) : NaN;
}

/** dd/mm từ ngày ISO. */
export function shortVi(iso) {
  return dayVi(iso).slice(0, 5);
}

/**
 * Hình của biểu đồ lịch sử dự báo (nhanxet 14/12/2026 mục 2.3) từ `history` của máy chủ; `null` khi
 * chưa đủ hai điểm. Trục ngang là ngày chụp, trục dọc là số ngày sớm hơn điểm đầu (0 là đường gốc).
 * Trả `{ width, height, path, dots, zeroY, top, bottom, firstLabel, lastLabel, title, summary, caveat,
 * tone }`.
 */
export function historyChart(history, { width = 320, height = 140 } = {}) {
  const pts = (history?.points ?? []).filter((p) => Number.isFinite(dayIndex(p.date)));
  if (pts.length < 2) return null;
  const pad = { left: 30, right: 10, top: 12, bottom: 22 };
  const x0 = dayIndex(pts[0].date);
  const span = Math.max(1, dayIndex(pts[pts.length - 1].date) - x0);
  const vals = pts.map((p) => p.days_earlier);
  let hi = Math.max(0, ...vals);
  let lo = Math.min(0, ...vals);
  // Ít nhất 4 ngày trên trục dọc: dao động 1 ngày không trông như vách đá.
  if (hi - lo < 4) {
    const extra = 4 - (hi - lo);
    hi += Math.ceil(extra / 2);
    lo -= Math.floor(extra / 2);
  }
  const w = width - pad.left - pad.right;
  const h = height - pad.top - pad.bottom;
  const x = (iso) => pad.left + ((dayIndex(iso) - x0) / span) * w;
  const y = (v) => pad.top + ((hi - v) / (hi - lo)) * h;
  const dots = pts.map((p) => ({
    x: +x(p.date).toFixed(1),
    y: +y(p.days_earlier).toFixed(1),
    label: `${shortVi(p.date)}: ${dayVi(p.estimated_completion)}`,
  }));
  const shift = history.days_earlier ?? vals[vals.length - 1];
  return {
    width,
    height,
    path: dots.map((d, i) => `${i ? 'L' : 'M'}${d.x} ${d.y}`).join(' '),
    dots,
    zeroY: +y(0).toFixed(1),
    left: pad.left,
    right: width - pad.right,
    top: hi,
    bottom: lo,
    topY: pad.top,
    bottomY: pad.top + h,
    firstLabel: shortVi(pts[0].date),
    lastLabel: shortVi(pts[pts.length - 1].date),
    title: history.title ?? '',
    summary: history.summary ?? '',
    caveat: history.caveat ?? '',
    tone: shift > 0 ? 'good' : 'neutral',
  };
}
