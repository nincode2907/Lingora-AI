// Định dạng khoảng chờ tới lần ôn kế tiếp (máy chủ trả bằng giây) thành chữ tiếng Việt ngắn,
// hiện trên nút chấm: «1 phút», «10 phút», «4 ngày», «2 tháng». Hàm thuần, kiểm bằng `node --test`.

const MIN = 60;
const HOUR = 3600;
const DAY = 86400;

/** Giây → chữ ngắn; giá trị không hợp lệ (thiếu, âm, không phải số) trả chuỗi rỗng. */
export function formatInterval(secs) {
  if (typeof secs !== 'number' || !Number.isFinite(secs) || secs < 0) return '';
  if (secs < HOUR) return `${Math.max(1, Math.round(secs / MIN))} phút`;
  if (secs < DAY) {
    const h = Math.round(secs / HOUR);
    return h >= 24 ? '1 ngày' : `${h} giờ`;
  }
  const days = Math.round(secs / DAY);
  if (days < 30) return `${days} ngày`;
  if (days < 365) {
    const months = Math.round(days / 30);
    return months >= 12 ? '1 năm' : `${months} tháng`;
  }
  const years = Math.round((days / 365) * 10) / 10;
  return `${String(years).replace('.', ',')} năm`;
}

/**
 * Nhãn khoảng chờ cho 4 nút chấm của một thẻ, từ trường `next_intervals` của hàng đợi
 * ({ again, hard, good, easy }, giây). Máy chủ cũ chưa có trường này thì trả `{}` (nút không hiện
 * khoảng chờ, các nút vẫn dùng được).
 */
export function intervalLabels(card) {
  const iv = card?.next_intervals;
  const out = {};
  if (!iv || typeof iv !== 'object') return out;
  for (const k of ['again', 'hard', 'good', 'easy']) {
    const t = formatInterval(iv[k]);
    if (t) out[k] = t;
  }
  return out;
}
