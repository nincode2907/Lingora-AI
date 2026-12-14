// Phần thuần của màn Tiến bộ kiểu «hành trình» (Lingora Growth): chọn phần nào hiện theo dữ liệu có
// thật, dựng đường biểu đồ, toạ độ radar, lưới lịch hoạt động, câu chữ cho phần mở đầu và chi tiết
// ngày. Không tính số liệu nghiệp vụ (máy chủ tính, xem server/src/motivation/growth.rs); chỉ đổi số
// đã có sang dạng dễ vẽ và dễ đọc. Kiểm bằng `node --test`.

import { shortDay } from './dash-view.js';

// ---------------------------------------------------------------------------------------------
// Ngưỡng hiện từng phần (người mới không thấy tường số 0)
//
//   stage 'new'      chưa có ngày học nào và chưa có buổi học hoàn thành: chỉ hiện lời mở đầu, danh sách
//                    ba bước, nhận định của Coach (nếu máy chủ có), nhật ký (đã có mốc đặt mục tiêu).
//   hero             có ít nhất 1 ngày học.
//   chart            có ít nhất một kiến thức ghi nhớ ổn định (đường tích luỹ có chỗ để lên). Chưa có thì
//                    phần mở đầu hiện thanh «đang đi tới mục đầu tiên» (số ngày kể từ lần học đầu / 7).
//   tiles            như chart: ba ô +N Từ vựng / Kanji / Ngữ pháp chỉ có nghĩa khi đã có mục ổn định.
//   radar            từ 3 trục đủ dữ liệu trở lên (đa giác cần ba đỉnh); dưới đó hiện «đang gom dữ liệu»
//                    kèm thanh tiến tới ngưỡng của từng kỹ năng.
//   proof            có một cặp trước – sau, hoặc bằng chứng hằng tuần đã/đang soạn, hoặc đã có ≥1 ngày học.
//   weekly           Coach trả lời được và (có báo cáo, hoặc đã có ≥1 ngày học để nêu «cần thêm»).
//   heatmap          có ít nhất 1 ngày học; nút 90/365 ngày chỉ hiện khi lịch sử đủ dài.
//   details          có ít nhất 1 ngày học.
//   journal          có ít nhất 1 dòng nhật ký.

/** Số lượt tối thiểu để một kỹ năng có số (cùng hằng với máy chủ, growth.rs SKILL_MIN_ANSWERS). */
export const SKILL_MIN_ANSWERS = 20;
/** Số ngày ôn để mục đầu tiên có thể ghi nhớ ổn định (lịch giãn từ 7 ngày). */
export const STABLE_AFTER_DAYS = 7;

export const PERIODS = [
  { value: 'today', label: 'Hôm nay' },
  { value: '7d', label: '7 ngày' },
  { value: '30d', label: '30 ngày' },
];

export const HEAT_RANGES = [
  { value: 30, label: '30 ngày' },
  { value: 90, label: '90 ngày' },
  { value: 365, label: '365 ngày' },
];

/** Số ngày có học và số buổi hoàn thành → giai đoạn: 'new' | 'started'. */
export function stageOf(data) {
  const days = data?.rhythm?.total_days ?? 0;
  const sessions = data?.progress?.sessions ?? 0;
  return days > 0 || sessions > 0 ? 'started' : 'new';
}

export function enoughSkills(skills) {
  return (skills ?? []).filter((s) => s.enough).length;
}

/** Phần nào hiện. `ctx`: { coachOk, weekly, evidence } (các lệnh Coach và bằng chứng đã tải được chưa). */
export function sectionFlags(data, ctx = {}) {
  if (!data) return {};
  const started = stageOf(data) === 'started';
  const stable = data.hero?.[0]?.stable_now ?? data.progress?.solid_now ?? 0;
  const ev = ctx.evidence;
  const proofReal = (data.proof ?? []).length > 0 || ev?.status === 'ready' || ev?.status === 'pending';
  return {
    started,
    hero: started,
    chart: started && stable > 0,
    tiles: started && stable > 0,
    radar: enoughSkills(data.skills) >= 3,
    proof: proofReal || started,
    weekly: !!ctx.coachOk && (!!ctx.weekly?.report || (started && !!ctx.weekly)),
    heatmap: started,
    details: started,
    journal: (data.journey ?? []).length > 0,
  };
}

// ---------------------------------------------------------------------------------------------
// Phần mở đầu

/** Kỳ theo mã ('today' | '7d' | '30d') trong `data.hero`. */
export function heroPeriod(data, key) {
  return (data?.hero ?? []).find((p) => p.key === key) ?? null;
}

const PERIOD_PHRASE = { today: 'Hôm nay', '7d': '7 ngày qua', '30d': '30 ngày qua' };

/** Một câu cho phần mở đầu, từ số thật của kỳ. */
export function heroSentence(p) {
  if (!p) return '';
  const lead = PERIOD_PHRASE[p.key] ?? 'Trong kỳ này';
  const gained = p.stabilised?.total ?? 0;
  // Mới dùng app chưa hết kỳ thì mẫu số là số ngày từ lúc bắt đầu (máy chủ tính `span_days`).
  const span = p.span_days ?? (p.key === '7d' ? 7 : p.key === '30d' ? 30 : 1);
  const days = p.key === 'today' ? '' : ` học ${p.days_studied}/${span} ngày`;
  if (gained > 0) {
    return p.key === 'today'
      ? `Hôm nay sếp có thêm ${gained} kiến thức ghi nhớ ổn định.`
      : `${lead} sếp${days}, có thêm ${gained} kiến thức ghi nhớ ổn định.`;
  }
  if (p.minutes > 0 || p.answers > 0) {
    // Mục mới học trong kỳ chưa thể ổn định ngay (cần vài lần ôn cách ngày): nói rõ để «+0» không bị
    // hiểu là chưa học được gì.
    const started = p.started?.total ?? 0;
    const fresh = started > 0
      ? ` Sếp bắt đầu học ${started} mục mới (${kindsText(p.started)}); mục mới cần qua vài lần ôn cách ngày mới tính là ghi nhớ ổn định.`
      : ' Các mục đang đi đúng lịch ôn để ổn định.';
    return p.key === 'today'
      ? `Hôm nay sếp đã học ${p.minutes} phút.${fresh}`
      : `${lead} sếp${days}, ${p.minutes} phút. Chưa có mục mới ổn định thêm.${fresh}`;
  }
  return p.key === 'today'
    ? 'Hôm nay sếp chưa học. Một buổi 5 phút là đủ để giữ nhịp.'
    : `${lead} sếp chưa học. Một buổi 5 phút là đủ để quay lại nhịp.`;
}

/** Số ngày từ lần học đầu tới hôm nay (kể cả hai đầu), để vẽ thanh «tới mục đầu tiên». */
export function daysSince(firstDay, today) {
  if (!firstDay || !today) return 0;
  const [y1, m1, d1] = firstDay.split('-').map(Number);
  const [y2, m2, d2] = today.split('-').map(Number);
  return Math.max(0, Math.round((Date.UTC(y2, m2 - 1, d2) - Date.UTC(y1, m1 - 1, d1)) / 86_400_000) + 1);
}

/** Tỉ lệ 0–1 của thanh «tới mục ổn định đầu tiên». */
export function firstStableRatio(firstDay, today) {
  return Math.min(1, daysSince(firstDay, today) / STABLE_AFTER_DAYS);
}

/**
 * Đường và vùng tô cho đường tích luỹ trong hệ `w` × `h` (y từ trên xuống). Thang dọc bắt đầu từ giá trị
 * nhỏ nhất của kỳ, rộng ít nhất `minSpan` để thay đổi nhỏ không bị phóng thành dốc đứng. Trả
 * { line, area, last: {x, y} } hoặc null khi dưới 2 điểm.
 */
export function seriesPath(series, { w = 100, h = 40, pad = 4, minSpan = 4 } = {}) {
  const pts = series ?? [];
  if (pts.length < 2) return null;
  const vals = pts.map((p) => p.value);
  const min = Math.min(...vals);
  const span = Math.max(minSpan, Math.max(...vals) - min);
  const f = (n) => Math.round(n * 100) / 100;
  const xy = pts.map((p, i) => [(i / (pts.length - 1)) * w, h - pad - ((p.value - min) / span) * (h - 2 * pad)]);
  const line = xy.map(([x, y], i) => `${i ? 'L' : 'M'}${f(x)},${f(y)}`).join(' ');
  const last = xy[xy.length - 1];
  return { line, area: `${line} L${w},${h} L0,${h} Z`, last: { x: f(last[0]), y: f(last[1]) } };
}

/** Nhãn đầu và cuối trục của đường tích luỹ. */
export function seriesAxis(period) {
  if (!period) return ['', ''];
  if (period.key === 'today') return ['0:00', 'Bây giờ'];
  return [shortDay(period.from), 'Hôm nay'];
}

// ---------------------------------------------------------------------------------------------
// Đếm lên

export const easeOutCubic = (t) => 1 - Math.pow(1 - Math.min(1, Math.max(0, t)), 3);

/** Giá trị đang hiện của một số đếm lên, ở tiến độ `t` (0–1), làm tròn. */
export function countAt(from, to, t) {
  return Math.round(from + (to - from) * easeOutCubic(t));
}

// ---------------------------------------------------------------------------------------------
// Radar năng lực

/**
 * Toạ độ radar. Trả { axes: [{key,label,angle,x,y,lx,ly,anchor,enough,value,prev,answers,need}], rings,
 * polygon, prevPolygon } trong hệ toạ độ SVG với tâm (cx, cy) và bán kính r. Đa giác chỉ có khi từ 3
 * trục đủ dữ liệu; chỉ nối các trục đủ dữ liệu (trục thiếu dữ liệu không bị kéo về 0).
 */
export function radarGeometry(skills, { cx = 150, cy = 130, r = 96, labelGap = 24 } = {}) {
  const list = skills ?? [];
  const n = list.length || 1;
  const f = (v) => Math.round(v * 100) / 100;
  const pt = (angle, rad) => [cx + Math.cos(angle) * rad, cy + Math.sin(angle) * rad];
  const axes = list.map((s, i) => {
    const angle = -Math.PI / 2 + (i * 2 * Math.PI) / n;
    const [x, y] = pt(angle, r);
    const [lx, ly] = pt(angle, r + labelGap);
    const c = Math.cos(angle);
    return {
      key: s.key,
      label: s.label,
      angle,
      x: f(x),
      y: f(y),
      lx: f(lx),
      ly: f(ly),
      anchor: Math.abs(c) < 0.2 ? 'middle' : c > 0 ? 'start' : 'end',
      enough: !!s.enough,
      value: s.value ?? null,
      prev: s.prev ?? null,
      answers: s.answers ?? 0,
      need: s.need ?? SKILL_MIN_ANSWERS,
    };
  });
  const poly = (pick) => {
    const pts = axes
      .map((a) => ({ a, v: pick(a) }))
      .filter((p) => p.v !== null && p.v !== undefined);
    if (pts.length < 3) return null;
    return pts.map(({ a, v }, i) => `${i ? 'L' : 'M'}${f(cx + Math.cos(a.angle) * r * v)},${f(cy + Math.sin(a.angle) * r * v)}`).join(' ') + ' Z';
  };
  const ring = (k) =>
    axes.map((a, i) => `${i ? 'L' : 'M'}${f(cx + Math.cos(a.angle) * r * k)},${f(cy + Math.sin(a.angle) * r * k)}`).join(' ') + ' Z';
  return {
    axes,
    rings: [0.25, 0.5, 0.75, 1].map(ring),
    polygon: poly((a) => (a.enough ? a.value : null)),
    prevPolygon: poly((a) => (a.enough ? a.prev : null)),
  };
}

/** «72%» từ 0–1; null thì «—». */
export function percentText(v) {
  return v === null || v === undefined ? '—' : `${Math.round(v * 100)}%`;
}

/** Thay đổi so với 30 ngày trước, tính bằng điểm phần trăm: «+8 điểm», «−3 điểm», «giữ nguyên». null khi thiếu. */
export function skillDelta(s) {
  if (s?.value === null || s?.value === undefined || s?.prev === null || s?.prev === undefined) return null;
  const d = Math.round((s.value - s.prev) * 100);
  if (d === 0) return { text: 'giữ nguyên', tone: 'flat' };
  return d > 0 ? { text: `+${d} điểm`, tone: 'up' } : { text: `−${-d} điểm`, tone: 'down' };
}

/** Dòng mô tả một kỹ năng cho danh sách dưới radar. */
export function skillLine(s) {
  if (s.enough) return percentText(s.value);
  return `chưa đủ dữ liệu · ${Math.min(s.answers ?? 0, s.need ?? SKILL_MIN_ANSWERS)}/${s.need ?? SKILL_MIN_ANSWERS} câu kiểm chứng`;
}

/**
 * Lượt tự chấm (thẻ lật) của một trục: công sức đã ghi nhận, tách khỏi số câu kiểm chứng khách quan
 * (nhanxet 14/12/2026, mục 4). Rỗng khi không có.
 */
export function selfRatedText(s) {
  const n = Number(s?.self_rated) || 0;
  return n > 0 ? `${n} lượt tự đánh giá (thẻ lật), không tính vào điểm` : '';
}

/** Tỉ lệ 0–1 tới ngưỡng dữ liệu của một kỹ năng. */
export function skillFill(s) {
  const need = s.need ?? SKILL_MIN_ANSWERS;
  return Math.min(1, (s.answers ?? 0) / need);
}

// ---------------------------------------------------------------------------------------------
// Lịch hoạt động (kiểu GitHub)

export const ACTIVITY_LABELS = ['Chưa học', 'Học nhẹ', 'Học vừa', 'Học nhiều'];

/** Thứ trong tuần của 'YYYY-MM-DD', 0 = Thứ Hai … 6 = Chủ nhật. */
export function weekdayIndex(day) {
  const [y, m, d] = day.split('-').map(Number);
  return (new Date(Date.UTC(y, m - 1, d)).getUTCDay() + 6) % 7;
}

/** Các ngày `days` gần nhất (cũ trước) từ danh sách lịch của máy chủ. */
export function lastDays(heatmap, days) {
  const list = heatmap ?? [];
  return list.slice(Math.max(0, list.length - days));
}

/**
 * Lưới cột = tuần, hàng = Thứ Hai … Chủ nhật. Trả { columns: [[ô|null ×7]], months: [{col, label}] };
 * nhãn tháng ở cột đầu tiên có ngày đầu tháng (hoặc cột đầu).
 */
export function heatGrid(cells) {
  const columns = [];
  let col = [];
  (cells ?? []).forEach((c, i) => {
    if (i === 0) col = Array(weekdayIndex(c.day)).fill(null);
    col.push(c);
    if (col.length === 7) {
      columns.push(col);
      col = [];
    }
  });
  if (col.length) {
    while (col.length < 7) col.push(null);
    columns.push(col);
  }
  // Nhãn tháng ở cột đầu và ở cột có ngày mùng 1; cách nhau ít nhất 2 cột để chữ không chồng.
  const months = [];
  columns.forEach((cs, i) => {
    const first = cs.find((c) => c?.day.endsWith('-01'));
    const m = (first ?? cs.find(Boolean))?.day.slice(5, 7);
    if (!m || (i > 0 && !first)) return;
    const last = months[months.length - 1];
    if (last && (last.month === m || i - last.col < 2)) return;
    months.push({ col: i, month: m, label: `Th${Number(m)}` });
  });
  return { columns, months };
}

/**
 * Số ngày thật sự vẽ: không quá `range`, và không vẽ cả tháng ô trống cho người mới (tối thiểu 14 ngày, tức hai
 * tuần, rồi dài ra theo số ngày kể từ lần học đầu).
 */
export function heatSpan(range, firstDay, today) {
  return Math.min(range, Math.max(14, daysSince(firstDay, today)));
}

/** Nút 30/90/365 ngày nào hiện: chỉ những khoảng mà lịch sử đã đủ dài (luôn có 30). */
export function visibleRanges(firstDay, today) {
  const span = daysSince(firstDay, today);
  return HEAT_RANGES.filter((r) => r.value === 30 || span > (r.value === 90 ? 30 : 90));
}

/** Mô tả một ô cho người đọc màn hình: «10/12 · Học vừa · 8 phút · ngày nghỉ của tuần». */
export function cellAria(c) {
  const parts = [shortDay(c.day), ACTIVITY_LABELS[c.activity] ?? ACTIVITY_LABELS[0]];
  if (c.minutes > 0) parts.push(`${c.minutes} phút`);
  if (c.answers > 0) parts.push(`${c.answers} câu`);
  if (c.rest) parts.push('ngày nghỉ của tuần, chuỗi vẫn giữ');
  return parts.join(' · ');
}

/** Ba số dưới lịch: tổng ngày học, đều đặn (từ ngày học đầu tiên), chuỗi hiện tại. */
export function heatStats(rhythm) {
  if (!rhythm) return [];
  const pct = rhythm.regularity_percent;
  const window = rhythm.window_days ?? 0;
  const regular = rhythm.regular_days ?? 0;
  return [
    { key: 'total', label: 'Tổng ngày học', value: String(rhythm.total_days ?? 0), sub: 'từ ngày đầu tiên' },
    {
      key: 'regular',
      label: 'Đều đặn',
      value: pct === null || pct === undefined ? (window > 0 ? `${regular}/${window}` : '—') : `${pct}%`,
      sub: window > 0 ? `${regular}/${window} ngày kể từ lần học đầu` : 'chưa có dữ liệu',
    },
    {
      key: 'streak',
      label: 'Chuỗi hiện tại',
      value: String(rhythm.streak?.current ?? 0),
      sub: (rhythm.streak?.best ?? 0) > 0 ? `dài nhất ${rhythm.streak.best} ngày` : 'ngày liên tiếp',
    },
  ];
}

// ---------------------------------------------------------------------------------------------
// Chi tiết một ngày

const KIND_NAMES = { words: 'từ vựng', kanji: 'kanji', grammar: 'mẫu ngữ pháp' };

/** «3 từ vựng · 2 kanji»; rỗng khi không có gì. */
export function kindsText(k) {
  if (!k) return '';
  return Object.entries(KIND_NAMES)
    .filter(([key]) => (k[key] ?? 0) > 0)
    .map(([key, name]) => `${k[key]} ${name}`)
    .join(' · ');
}

/** Các dòng của khung chi tiết ngày; mỗi dòng { key, title, text, items? }. Ngày không học thì một dòng nghỉ. */
export function dayLines(d) {
  if (!d) return [];
  if (!d.studied) {
    return [
      {
        key: 'none',
        title: d.rest ? 'Ngày nghỉ của tuần' : 'Chưa học',
        text: d.rest ? 'Chuỗi và các thành tựu vẫn giữ nguyên.' : 'Hôm đó sếp chưa học.',
      },
    ];
  }
  const lines = [];
  lines.push({
    key: 'time',
    title: 'Thời gian',
    text: `${d.minutes} phút · ${d.answers} câu${d.answers > 0 ? `, nhớ đúng ${d.correct}` : ''}${d.sessions > 0 ? ` · ${d.sessions} buổi hoàn thành` : ''}`,
  });
  if (d.learned?.total > 0) lines.push({ key: 'learned', title: 'Học mới', text: kindsText(d.learned), items: d.learned_items });
  if (d.reviewed?.total > 0) lines.push({ key: 'reviewed', title: 'Ôn lại', text: kindsText(d.reviewed), items: d.reviewed_items });
  if (d.stabilised?.total > 0) lines.push({ key: 'stable', title: 'Được củng cố', text: `${kindsText(d.stabilised)} đã ghi nhớ ổn định` });
  if (d.reading?.attempts > 0) lines.push({ key: 'reading', title: 'Đọc hiểu', text: `${d.reading.correct}/${d.reading.total} câu đúng` });
  for (const a of d.achievements ?? []) lines.push({ key: `a-${a.title}`, title: 'Cột mốc', text: a.title });
  return lines;
}

// ---------------------------------------------------------------------------------------------
// Bằng chứng trước – sau

function ddmm(day) {
  return day ? shortDay(day) : '';
}

/** Một cặp trước – sau của máy chủ → { text, before, after, stable }. */
export function proofView(p) {
  const days = Math.max(0, p.interval_days ?? 0);
  const sameDay = !p.stable && !!p.wrong_day && p.wrong_day === p.fixed_day;
  return {
    key: p.item_id,
    text: p.text,
    beforeDay: ddmm(p.wrong_day),
    before: p.wrong_total > 1 ? `Chưa nhớ được (sai ${p.wrong_total} lần)` : 'Chưa nhớ được',
    afterDay: ddmm(p.fixed_day),
    after: sameDay
      ? `Đã nhớ lại được (${p.correct_since} lượt liền trong ngày)`
      : `Đã nhớ đúng ${p.correct_since} lượt liền${days > 0 ? `, lịch ôn giãn ${days} ngày` : ''}`,
    // Nhớ lại ngay trong ngày vừa sai chưa phải ghi nhớ qua khoảng nghỉ: công nhận tiến bộ, không khẳng định đã thuộc.
    note: sameDay ? 'Chờ kiểm chứng khả năng ghi nhớ sau khoảng nghỉ.' : '',
    stable: !!p.stable,
  };
}

/** Một mục của bằng chứng hằng tuần → cặp trước – sau (mục mới học tuần trước mà vẫn nhớ). */
export function weeklyEvidenceView(e) {
  const known = e.answers_before > 0;
  return {
    key: e.item_id,
    text: e.text,
    beforeDay: known ? '' : ddmm(e.first_day),
    before: known ? `${e.answers_before} lượt ôn trước tuần đó` : 'Chưa học',
    afterDay: '',
    after: `Nay nhớ ${e.correct_now}/${e.answers_now} lượt${e.interval_days > 0 ? `, lịch ôn giãn ${e.interval_days} ngày` : ''}`,
    stable: !!e.solid,
  };
}

// ---------------------------------------------------------------------------------------------
// Ba bước của người mới

export function firstStepsList(steps, evidenceReady = false) {
  const s = steps ?? {};
  const list = [
    { key: 'goal', label: 'Đã đặt mục tiêu', done: !!s.goal_set },
    { key: 'session', label: 'Hoàn thành buổi học đầu tiên', done: !!s.first_session },
    { key: 'proof', label: 'Bằng chứng tiến bộ đầu tiên', done: !!s.first_proof || evidenceReady },
  ];
  const done = list.filter((i) => i.done).length;
  return { list, done, ratio: done / list.length };
}

// ---------------------------------------------------------------------------------------------
// Cột mốc thật vừa đạt (chỉ lúc đạt thật mới có hiệu ứng, không có phần thưởng ảo)

/** Thành tựu của hôm nay mà màn này chưa từng báo (so với mã đã thấy lưu ở máy). */
export function newMilestones(achievements, seen, today) {
  const seenSet = new Set(seen ?? []);
  return (achievements ?? []).filter((a) => a.local_day === today && !seenSet.has(a.code));
}

// ---------------------------------------------------------------------------------------------
// Báo cáo tuần của Coach

export const VERDICT_LABELS = {
  worked: 'Có tác dụng',
  mixed: 'Kết quả lẫn lộn',
  no_effect: 'Chưa thấy tác dụng',
  too_early: 'Còn quá sớm',
};

export const INSIGHT_KIND_LABELS = {
  strength: 'Điểm mạnh',
  weakness: 'Cần chú ý',
  habit: 'Thói quen',
  method: 'Cách học',
  progress: 'Tiến bộ',
};

function unitText(v, unit) {
  if (v === null || v === undefined) return '—';
  switch (unit) {
    case 'percent':
      return `${Math.round(v <= 1 ? v * 100 : v)}%`;
    case 'seconds':
      return v >= 90 ? `${Math.round(v / 60)} phút` : `${Math.round(v)} giây`;
    case 'days':
      return `${Math.round(v)} ngày`;
    default:
      return String(Math.round(v * 10) / 10);
  }
}

/** Chỉ số tuần: { label, prev, cur, tone } với tone 'up' (tốt lên) | 'down' (xấu đi) | 'flat'. */
export function metricView(m) {
  const same = m.prev === m.cur || m.prev === null || m.prev === undefined;
  let tone = 'flat';
  if (!same && m.cur !== null && m.cur !== undefined) {
    const rose = m.cur > m.prev;
    const good = m.better === 'down' ? !rose : rose;
    tone = good ? 'up' : 'down';
  }
  return { key: m.key, label: m.label, prev: unitText(m.prev, m.unit), cur: unitText(m.cur, m.unit), tone };
}

/** Nhận định đầu tiên đủ đẹp để hiện: tối đa `n` mục, không rỗng. */
export function topInsights(insights, n = 3) {
  // Máy chủ trả mới trước. Mỗi loại chỉ giữ nhận định mới nhất (đang áp dụng): đổi mục tiêu sinh nhận
  // định mới thì bản cũ (như «30 phút» trước khi đổi sang «20 phút») là lịch sử, xem ở màn Coach.
  const seen = new Set();
  const out = [];
  for (const i of insights?.items ?? []) {
    if (typeof i.text !== 'string' || !i.text.trim() || seen.has(i.kind)) continue;
    seen.add(i.kind);
    out.push(i);
  }
  return out.slice(0, n);
}

/** «11/12» từ thời điểm ISO (giờ máy), rỗng khi không đọc được. */
export function shortDate(iso) {
  const t = new Date(iso);
  if (Number.isNaN(t.getTime())) return '';
  return `${String(t.getDate()).padStart(2, '0')}/${String(t.getMonth() + 1).padStart(2, '0')}`;
}

/** Khối Coach hiện gì: 'insights' | 'brief' | 'needs' | null (null thì ẩn thẻ). */
export function coachMode(insights, brief) {
  if (topInsights(insights).length > 0) return 'insights';
  if (brief && typeof brief.message === 'string' && brief.message.trim()) return 'brief';
  if (brief && typeof brief.needs === 'string' && brief.needs.trim()) return 'needs';
  return null;
}
