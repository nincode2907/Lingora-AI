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
 * Các đường của biểu đồ tải ôn 30 ngày, theo phút cần mỗi ngày (nhu cầu: kể cả phần không kịp làm trong
 * ngân sách); lịch đã biết tính bằng lượt × thời gian một lượt:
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
      values: sc.required_minutes ?? (sc.reviews ?? []).map((n) => round1(minutesOf(n, ms))),
      backlog: sc.backlog ?? [],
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

/** Số ngày học mỗi tuần, có thể lẻ tới 0,25: «7», «6,75». */
export function daysText(n) {
  return Number.isFinite(n) ? String(n).replace('.', ',') : '';
}

/**
 * Một nhịp mỗi ngày học (có thể lẻ) bằng lời, đứng trước tên loại: 4 → «4», 3,5 → «3–4» (xen kẽ),
 * 0,5 → «2 ngày 1». Cùng cách viết với `roadmap::rate_text` ở máy chủ.
 */
export function rateText(r) {
  if (!(r > 0)) return '0';
  if (r < 1) return `${Math.round(1 / r)} ngày 1`;
  return Number.isInteger(r) ? num(r) : `${Math.floor(r)}–${Math.ceil(r)}`;
}

/** Một dòng «x từ · y mẫu · z chữ Hán»; nhịp lẻ viết theo `rateText`. */
export function kindsLine(w, g, k) {
  return `${rateText(w)} từ · ${rateText(g)} mẫu · ${rateText(k)} chữ Hán`;
}

/** Các phần «3 từ», «2 ngày 1 mẫu ngữ pháp», tách loại có mỗi ngày và loại thưa hơn; bỏ loại không có. */
function planParts(w, k, g) {
  const parts = [
    [w, 'từ'],
    [k, 'kanji'],
    [g, 'mẫu ngữ pháp'],
  ].filter(([n]) => n > 0);
  const text = (rows) => rows.map(([n, unit]) => `${rateText(n)} ${unit}`).join(', ');
  return { daily: text(parts.filter(([n]) => n >= 1)), slow: text(parts.filter(([n]) => n < 1)) };
}

/** «3 từ, 2 kanji, 1 mẫu ngữ pháp»: số mục nguyên của một ngày. */
const dayPlan = (w, k, g) => planParts(w, k, g).daily;

/**
 * Dòng dưới ba con số một năm: nhịp mỗi ngày đã dùng để tính, và số ngày thẻ ôn chiếm giờ (vì sao con
 * số nhỏ hơn nhịp nhân số ngày). Rỗng khi phương án không có mục mới.
 */
export function yearBasis(o) {
  const { daily, slow } = planParts(o?.words_per_day, o?.kanji_per_day, o?.grammar_per_day);
  const plan = [daily && `${daily} mỗi ngày học`, slow].filter(Boolean).join(' và ');
  if (!plan) return '';
  const tight = o.squeezed_days > 0 ? `, trừ khoảng ${num(o.squeezed_days)} ngày nhiều thẻ ôn phải học ít hơn` : '';
  return `Với ${plan}${tight}.`;
}

/** Bài hôm nay khác nhịp dùng cho dự báo của nhịp đang áp dụng: nói vì sao. Giống nhau thì rỗng. */
export function todayDiffers(o, today) {
  if (!o?.current || !today) return '';
  // Nhịp lẻ thì ngày nhiều ngày ít hơn nhau một mục là đúng kế hoạch, không phải khác.
  const same = (n, rate) => Math.abs(n - rate) < 1;
  if (same(today.words, o.words_per_day) && same(today.kanji, o.kanji_per_day) && same(today.grammar, o.grammar_per_day)) return '';
  const plan = dayPlan(today.words, today.kanji, today.grammar) || 'không có mục mới';
  return `Bài hôm nay là ${plan} vì được chia từ đầu ngày, theo số thẻ ôn và số đo lúc đó. Ngày mai app chia lại.`;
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
    backlog: c.backlog ?? 0,
  }));
}

/**
 * Bảng so sánh “hiện tại” với “thêm 1 từ mỗi ngày học” theo từng mốc: số từ tiếp cận, chênh lệch, và
 * phút cần mỗi ngày học của mỗi bên (để thấy được gì và đổi lại gì).
 */
export function plusOneRows(sim) {
  const a = sim?.base?.checkpoints ?? [];
  const b = sim?.plus_one?.checkpoints ?? [];
  return a.map((c, i) => {
    const p = b[i] ?? c;
    return {
      days: c.days,
      label: c.days === 365 ? '1 năm' : `${c.days} ngày`,
      base: c.words,
      plus: p.words,
      diff: p.words - c.words,
      baseMinutes: c.avg_minutes,
      plusMinutes: p.avg_minutes,
    };
  });
}

/** Chênh lệch có dấu: «+312», «0». */
export function signed(n) {
  return n > 0 ? `+${num(n)}` : num(n);
}

/** Cơ cấu thời gian tháng đầu của một phương án: «12 phút ôn · 8 phút học mới». */
export function splitText(o) {
  if (!o) return '';
  const reading = o.reading_minutes > 0 ? ` · ${num(o.reading_minutes)} phút đọc` : '';
  return `${num(o.review_minutes_month1)} phút ôn thẻ · ${num(o.new_minutes_month1)} phút học mới${reading}`;
}

/**
 * Câu «thêm 1 từ mỗi ngày học», tính theo từng loại ở mốc cuối (một năm) cho khớp bảng bên trên: thêm
 * từ có thể làm bớt mẫu và chữ Hán vì thời gian ôn tăng, nên tổng số mục có khi không tăng dù số từ
 * tăng. Không có mốc thì dùng `plus_one_items` (tổng) của máy chủ.
 */
export function plusOneText(sim) {
  if (!sim) return '';
  const r = sim.plus_one_reviews_per_day ?? 0;
  const reviews = `khoảng ${r.toLocaleString('vi-VN')} lượt ôn thêm mỗi ngày học`;
  const a = sim.base?.checkpoints?.at?.(-1);
  const b = sim.plus_one?.checkpoints?.at?.(-1);
  if (!a || !b) {
    const n = sim.plus_one_items ?? 0;
    if (n <= 0) return 'Thêm 1 từ mỗi ngày học không tiếp cận thêm được mục nào: phạm vi đã hết từ để học hoặc thời gian ôn đã kín.';
    return `Thêm 1 từ mỗi ngày học: sau một năm tiếp cận thêm ${num(n)} mục, đổi lại ${reviews}.`;
  }
  const dw = (b.words ?? 0) - (a.words ?? 0);
  const dOther = (b.grammar ?? 0) + (b.kanji ?? 0) - (a.grammar ?? 0) - (a.kanji ?? 0);
  const total = dw + dOther;
  if (dw <= 0) return 'Thêm 1 từ mỗi ngày học không tiếp cận thêm được từ nào: phạm vi đã hết từ để học hoặc thời gian ôn đã kín.';
  if (dOther < 0) {
    const net = total > 0 ? `tổng cộng vẫn thêm ${num(total)} mục` : total < 0 ? `tổng cộng ít hơn ${num(-total)} mục` : 'tổng số mục không đổi';
    return `Thêm 1 từ mỗi ngày học: sau một năm thêm ${num(dw)} từ, nhưng bớt ${num(-dOther)} mẫu và chữ Hán vì thời gian ôn tăng (${reviews}); ${net}.`;
  }
  return `Thêm 1 từ mỗi ngày học: sau một năm tiếp cận thêm ${num(dw)} từ, đổi lại ${reviews}.`;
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
  ease_backlog: 'Giảm tải: thẻ tồn',
  ease_recall: 'Giảm tải: nhớ kém',
};

/** Ba mức dữ liệu của dự báo (phân loại, không phải thang thống kê). Mức ba chưa có trong app. */
export const CONFIDENCE_TIERS = [
  { level: 'initial', label: 'Dữ liệu ban đầu', text: 'Dùng giả định và kết quả từ những buổi học đầu.' },
  { level: 'personal', label: 'Dự báo cá nhân hoá', text: 'Đã có dữ liệu qua nhiều buổi và khoảng ôn.' },
  {
    level: 'calibrated',
    label: 'Dự báo được hiệu chỉnh',
    text: 'Đã đối chiếu nhiều lần dự báo cũ với kết quả học thật. App chưa có mức này.',
  },
];

/**
 * Một câu kết luận đặt trên biểu đồ tải. Mô phỏng luôn dừng ở ngân sách phút nên «không quá ngân sách»
 * chưa có nghĩa là vừa sức: phần ôn không kịp dồn thành thẻ tồn. Vì vậy câu dựa trên thẻ tồn cuối 30 ngày
 * trước, số ngày cần quá ngân sách sau. `''` khi chưa có kịch bản.
 */
export function loadVerdict(fc) {
  const sc = fc?.scenarios ?? [];
  if (!sc.length) return '';
  const m = fc.minutes_per_day;
  const backed = sc.filter((s) => (s.end_backlog ?? 0) > 0);
  const over = sc.filter((s) => (s.over_budget_days ?? 0) > 0);
  if (!backed.length) {
    if (!over.length) {
      return `Nhịp hiện tại vừa sức: cả ${sc.length} kịch bản mô phỏng đều làm hết việc đến hạn trong ${m} phút mỗi ngày, không để lại thẻ tồn.`;
    }
    const list = over.map((s) => `“${s.label}”: ${s.over_budget_days} ngày`).join('; ');
    return `Có ngày cần hơn ${m} phút (${list}), nhưng các ngày sau làm bù kịp nên cuối 30 ngày không còn thẻ tồn.`;
  }
  const list = backed.map((s) => `“${s.label}”: khoảng ${num(s.end_backlog)} thẻ`).join('; ');
  if (backed.length === sc.length) {
    return `Chưa vừa sức: mỗi ngày vẫn chỉ học ${m} phút nhưng phần ôn không kịp dồn lại, cuối 30 ngày còn thẻ tồn ở cả ${sc.length} kịch bản (${list}).`;
  }
  const ok = sc.filter((s) => !(s.end_backlog > 0)).map((s) => `“${s.label}”`).join(', ');
  return `Vừa sức ở kịch bản ${ok}; nếu nhớ kém hơn thì phần ôn không kịp dồn lại, cuối 30 ngày còn thẻ tồn (${list}).`;
}

/**
 * Ba con số của một kịch bản, tách bạch: phút học thật mỗi ngày học (trong ngân sách), phút cần để làm hết
 * việc đến hạn, và thẻ tồn cuối 30 ngày. `null` khi không có kịch bản.
 */
export function loadNumbers(s) {
  if (!s) return null;
  const done = (s.completed_minutes ?? []).filter((v) => v > 0);
  const avg = done.length ? done.reduce((a, b) => a + b, 0) / done.length : 0;
  return { done: round1(avg), need: round1(s.avg_minutes ?? 0), backlog: s.end_backlog ?? 0 };
}

// ---------------------------------------------------------------------------------------------
// Tab Chiến lược và Mô phỏng (nhanxet 12/12): kết luận trước, chi tiết khi sếp muốn xem.

/**
 * Câu kết luận đầu thẻ chiến lược, từ phương án Coach khuyên (nếu có) và tín hiệu nhịp học của app.
 * Không có phương án được khuyên thì nói theo tín hiệu; không bao giờ tự khuyên tăng khi tín hiệu không cho.
 */
export function strategyHeadline(advice, options, signal) {
  const cur = (options ?? []).find((o) => o.current);
  const rec = (options ?? []).find((o) => o.key === advice?.recommend);
  if (rec && !rec.current) return `Sếp có thể thử nhịp ${rec.minutes} phút mỗi ngày.`;
  const keep = cur ? `giữ nhịp ${cur.minutes} phút` : 'giữ nhịp hiện tại';
  switch (signal) {
    case 'increase':
      return rec?.current ? `Trước mắt, sếp nên ${keep}.` : 'Sếp có thể thử tăng thời gian học.';
    case 'ease_backlog':
      return `Sếp nên ${keep} và để thẻ ôn đi trước.`;
    case 'ease_recall':
      return `Sếp nên ${keep} và bớt mục mới cho tới khi nhớ chắc hơn.`;
    default:
      return `Trước mắt, sếp nên ${keep}.`;
  }
}

/** Câu đầu của một đoạn (để nhận định ngắn: tối đa một câu ở Hành trình). */
export function firstSentence(text) {
  const t = String(text ?? '').trim();
  const m = t.match(/^.*?[.!?…](?=\s|$)/u);
  return m ? m[0] : t;
}

/** Ba loại kiến thức tiếp cận sau một năm của một lần mô phỏng (mốc cuối), hoặc `null`. */
export function yearKinds(acc) {
  const c = acc?.checkpoints?.at?.(-1);
  return c ? { words: c.words ?? 0, kanji: c.kanji ?? 0, grammar: c.grammar ?? 0 } : null;
}

const KIND_ROWS = [
  { key: 'words', label: 'Từ vựng' },
  { key: 'kanji', label: 'Kanji' },
  { key: 'grammar', label: 'Ngữ pháp' },
];

/**
 * Thanh so sánh từng loại: phần của nhịp hiện tại và phần tăng thêm (hoặc bớt đi) ở nhịp đang thử.
 * Mỗi loại có thang riêng (số từ lớn hơn hẳn số mẫu); `cur`/`extra` là tỉ lệ 0..1 của thanh.
 */
export function kindBars(current, trial) {
  if (!trial) return [];
  return KIND_ROWS.map(({ key, label }) => {
    const t = trial[key] ?? 0;
    const c = current?.[key] ?? t;
    const top = Math.max(t, c, 1);
    return {
      key,
      label,
      value: t,
      diff: t - c,
      cur: Math.min(t, c) / top,
      extra: Math.max(0, t - c) / top,
    };
  });
}

/** Số từ thêm được sau một năm khi học thêm 1 từ mỗi ngày học (mốc cuối), hoặc `null`. */
export function plusOneWords(sim) {
  const a = sim?.base?.checkpoints?.at?.(-1);
  const b = sim?.plus_one?.checkpoints?.at?.(-1);
  return a && b ? (b.words ?? 0) - (a.words ?? 0) : null;
}
