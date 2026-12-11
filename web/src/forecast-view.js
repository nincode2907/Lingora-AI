// Phần hiển thị của dự báo lịch ôn, ba phương án và mô phỏng tích lũy (đợt 3). Mọi con số do máy chủ
// tính (`GET /roadmap/forecast`, `GET /roadmap/simulate`); ở đây chỉ đổi đơn vị và sắp xếp để vẽ.
// Kiểm bằng `node --test`.

/** Màu các kịch bản (bộ màu đã kiểm bằng validate_palette: thứ tự cố định, không xoay vòng). */
export const SERIES = [
  { key: 'normal', color: '#257de0', short: 'Thông thường' },
  { key: 'hard', color: '#f47230', short: 'Nhiều lỗi' },
  { key: 'good', color: '#00b894', short: 'Thuận lợi' },
];
/** Lịch đã biết: đường tham chiếu màu trung tính, nét đứt. */
export const KNOWN_COLOR = '#8a9b97';

const minutesOf = (reviews, msPerCard) => (reviews * msPerCard) / 60000;
const round1 = (x) => Math.round(x * 10) / 10;

/**
 * Các đường của biểu đồ tải ôn 30 ngày, theo phút mỗi ngày (lượt × thời gian một lượt):
 * [{ key, label, short, color, dashed, values }] (`short`: nhãn ở cuối đường, vừa lề phải). Lịch đã biết đi trước (tham chiếu), rồi ba kịch bản.
 */
export function loadSeries(fc) {
  if (!fc) return [];
  const ms = fc.ms_per_card ?? 0;
  const out = [
    {
      key: 'known',
      label: 'Lịch đã biết',
      short: 'Đã biết',
      color: KNOWN_COLOR,
      dashed: true,
      values: (fc.known ?? []).map((n) => round1(minutesOf(n, ms))),
    },
  ];
  for (const s of SERIES) {
    const sc = (fc.scenarios ?? []).find((x) => x.key === s.key);
    if (!sc) continue;
    out.push({
      key: s.key,
      label: sc.label,
      short: s.short,
      color: s.color,
      dashed: false,
      values: (sc.reviews ?? []).map((n) => round1(minutesOf(n, ms))),
    });
  }
  return out;
}

const STEPS = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500];
/** Bước vạch tròn nhỏ nhất để từ 0 tới `v` có không quá 5 khoảng. */
function niceStep(v) {
  return STEPS.find((s) => Math.ceil(v / s) <= 5) ?? Math.ceil(v / 5);
}

/** Trần trục tung là bội của một bước tròn (5, 10, 25…), phủ được `v`. */
export function niceMax(v) {
  if (!Number.isFinite(v) || v <= 0) return 10;
  const step = niceStep(v);
  return Math.ceil(v / step) * step;
}

/** Các vạch trục tung từ 0 tới `max`, cách nhau một bước tròn. */
export function ticks(max) {
  const step = niceStep(max);
  const out = [];
  for (let t = 0; t <= max + 1e-9; t += step) out.push(t);
  return out;
}

/** Ngày thứ `i` (0 là hôm nay) dạng «dd/mm» từ ngày đầu `start` (YYYY-MM-DD). */
export function dayLabel(start, i) {
  const [y, m, d] = String(start).split('-').map(Number);
  const t = new Date(Date.UTC(y, m - 1, d + i));
  return `${String(t.getUTCDate()).padStart(2, '0')}/${String(t.getUTCMonth() + 1).padStart(2, '0')}`;
}

/** Số có dấu chấm ngăn nghìn kiểu Việt. */
export function num(n) {
  return Number.isFinite(n) ? Math.round(n).toLocaleString('vi-VN') : '';
}

/** Một dòng «x từ · y mẫu · z chữ Hán». */
export function kindsLine(w, g, k) {
  return `${num(w)} từ · ${num(g)} mẫu · ${num(k)} chữ Hán`;
}

/** Các dòng của bảng tích lũy (30/90/180/365 ngày). */
export function checkpointRows(acc) {
  return (acc?.checkpoints ?? []).map((c) => ({
    days: c.days,
    label: c.days === 365 ? '1 năm' : `${c.days} ngày`,
    items: kindsLine(c.words, c.grammar, c.kanji),
    total: c.words + c.grammar + c.kanji,
    minutes: c.avg_minutes,
    peak: c.peak_minutes,
  }));
}

/** Câu «thêm 1 từ mỗi ngày học». */
export function plusOneText(sim) {
  if (!sim) return '';
  const n = sim.plus_one_items ?? 0;
  const r = sim.plus_one_reviews_per_day ?? 0;
  if (n <= 0) return 'Thêm 1 từ mỗi ngày học không đổi được gì: phạm vi đã hết từ để học hoặc thời gian ôn đã kín.';
  return `Thêm 1 từ mỗi ngày học: sau một năm tiếp cận thêm ${num(n)} mục, đổi lại khoảng ${r.toLocaleString('vi-VN')} lượt ôn thêm mỗi ngày học.`;
}

/** Chuỗi phút gọn: «12 phút». */
export function minutesText(m) {
  return `${num(m)} phút`;
}

/** Lời Coach cho từng phương án (theo mã), và phương án được khuyên. */
export function adviceFor(advice, key) {
  return (advice?.options ?? []).find((o) => o.key === key)?.tradeoff ?? '';
}

/** Tên tín hiệu nhịp học do app tính. */
export const SIGNAL_LABELS = {
  increase: 'Có thể tăng',
  keep: 'Giữ nhịp',
  decrease: 'Nên giảm tải',
};
