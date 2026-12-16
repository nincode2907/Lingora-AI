// Hàm thuần cho đường đi của Lingora Path: toạ độ đường uốn, nhãn chương và nút, câu của Coach,
// đường mờ cho lúc chưa có lộ trình, lọc độ phủ theo phạm vi mục tiêu, câu kết quả của bảng «nếu học N
// phút». Không tính số liệu nghiệp vụ (máy chủ tính, kể cả bảng mô phỏng); chỉ đổi số đã có sang dạng
// dễ vẽ. Kiểm bằng `node --test`.
import { daysUntil } from './dash-view.js';

/** Độ lệch ngang (hệ số -1..1) lần lượt của các nút: đường uốn trái, phải, trái. */
const WIND = [0, 0.65, 1, 0.65, 0, -0.65, -1, -0.65];

/** Vị trí ngang (phần trăm bề rộng, 0–100) của `n` nút theo đường uốn; `amp` là biên độ. */
export function nodeXs(n, amp = 26) {
  return Array.from({ length: n }, (_, i) => Math.round((50 + amp * WIND[i % WIND.length]) * 100) / 100);
}

/**
 * Đường nối các nút (hệ toạ độ viewBox: x 0–100, y theo px). Nút i ở y = rowH × (i + 0.5);
 * mỗi đoạn là một đường cong bậc ba đi xuống.
 */
export function pathD(xs, rowH) {
  if (xs.length < 2) return '';
  const f = (v) => Math.round(v * 100) / 100;
  const y = (i) => rowH * (i + 0.5);
  let d = `M${f(xs[0])},${f(y(0))}`;
  for (let i = 1; i < xs.length; i++) {
    const k = rowH * 0.55;
    d += ` C${f(xs[i - 1])},${f(y(i - 1) + k)} ${f(xs[i])},${f(y(i) - k)} ${f(xs[i])},${f(y(i))}`;
  }
  return d;
}

/** Phần (0–1) đường nối đã đi qua: tới nút hiện tại; không có nút hiện tại thì cả đường nếu đã xong hết. */
export function doneFraction(nodes) {
  if (nodes.length < 2) return 0;
  const cur = nodes.findIndex((n) => n.status === 'current');
  if (cur >= 0) return cur / (nodes.length - 1);
  return nodes.every((n) => n.status === 'done') ? 1 : 0;
}

/** Nhãn nằm bên nào của nút: nút ở nửa trái thì nhãn bên phải, ngược lại. */
export function labelSide(x) {
  return x <= 50 ? 'right' : 'left';
}

/** 'YYYY-MM-DD' → «03/2027»; chuỗi lạ thì rỗng. */
function monthYear(day) {
  const m = /^(\d{4})-(\d{2})-\d{2}$/.exec(day ?? '');
  return m ? { y: m[1], m: m[2] } : null;
}

/** «Tháng 03 – 07/2027», khác năm thì «Tháng 12/2026 – 03/2027»; chỉ một đầu thì nêu một tháng. */
export function monthRange(start, end) {
  const a = monthYear(start);
  const b = monthYear(end ?? start);
  if (!a && !b) return '';
  if (!a || !b) return `Tháng ${(a ?? b).m}/${(a ?? b).y}`;
  if (a.y === b.y && a.m === b.m) return `Tháng ${a.m}/${a.y}`;
  return a.y === b.y ? `Tháng ${a.m} – ${b.m}/${b.y}` : `Tháng ${a.m}/${a.y} – ${b.m}/${b.y}`;
}

/** «13/12 – 16/12»; cùng một ngày thì một ngày; thiếu thì rỗng. */
export function dayRange(start, end) {
  const f = (d) => (/^\d{4}-(\d{2})-(\d{2})$/.test(d ?? '') ? `${d.slice(8, 10)}/${d.slice(5, 7)}` : '');
  const a = f(start);
  const b = f(end);
  if (!a && !b) return '';
  return !b || a === b ? a : !a ? b : `${a} – ${b}`;
}

/** «CHƯƠNG 01 · N5». */
export function chapterEyebrow(ch) {
  return `CHƯƠNG ${String(ch.index).padStart(2, '0')} · N${ch.level}`;
}

/** Chữ hiện trong nút xám theo trọng tâm của nút. */
const GLYPHS = { words: '語', grammar: '文', kanji: '漢', gap: '補', mixed: '学', docs: '書', ghost: '？' };
const HAN = /\p{Script=Han}/u;
/**
 * Chữ trong nút: nút Unit lấy chữ Hán đầu tiên trong các mục xem trước của nó (本 cho “Đồ vật và hành
 * động”, 行 cho “Đi lại…”), để mỗi Unit nhìn khác nhau theo nội dung; nút khác theo trọng tâm.
 */
export function nodeGlyph(node) {
  if (node?.unit) {
    for (const t of node.samples ?? []) {
      const c = [...String(t)].find((ch) => HAN.test(ch));
      if (c) return c;
    }
  }
  return GLYPHS[node?.kind] ?? '学';
}

/** Nút đã xong: `solid` (Unit đã vững) hay `learned` (đã học hết, còn đang củng cố). */
export function doneTone(node) {
  return node?.unit?.phase === 'solid' ? 'solid' : 'learned';
}

/** «19 từ · 9 mẫu · 11 chữ Hán» (chỉ nêu loại có mục). */
export function nodeCounts(n) {
  return [n.words ? `${n.words} từ` : '', n.grammar ? `${n.grammar} mẫu` : '', n.kanji ? `${n.kanji} chữ Hán` : '']
    .filter(Boolean)
    .join(' · ');
}

/** Tỉ lệ (0–1) đã xong của chương hoặc nút. */
export function doneRatio(done, total) {
  return total > 0 ? Math.min(1, Math.max(0, done / total)) : 0;
}

/** Tổng mục và đã xong của chương (từ, mẫu, chữ Hán). */
export function chapterTotals(ch) {
  return {
    total: (ch.words_total ?? 0) + (ch.grammar_total ?? 0) + (ch.kanji_total ?? 0),
    done: (ch.words_done ?? 0) + (ch.grammar_done ?? 0) + (ch.kanji_done ?? 0),
  };
}

/** Tìm nút theo id trong cả đường; trả { node, chapter } hoặc null. */
export function findNode(path, id) {
  for (const chapter of path?.chapters ?? []) {
    const node = chapter.nodes.find((n) => n.id === id);
    if (node) return { node, chapter };
  }
  return null;
}

/** Nút đang ở; không có thì null. */
export function currentNode(path) {
  return path?.current_node ? findNode(path, path.current_node) : null;
}

/**
 * Chương nào mở sẵn: chỉ chương đang ở (hoặc chương cuối nếu đã đi hết), cộng các chương người dùng
 * đã bật `toggled` (id → true/false ghi đè).
 */
export function expandedChapters(path, toggled = {}) {
  const out = {};
  const cur = path?.current_chapter;
  (path?.chapters ?? []).forEach((c, i) => {
    out[c.level] = c.level in toggled ? Boolean(toggled[c.level]) : i === cur;
  });
  return out;
}

/** Số ngày thành chữ: «12 ngày», «140 ngày (~5 tháng)», «866 ngày (~2 năm 4 tháng)». */
export function daysLabel(days) {
  const d = Math.max(0, Math.round(days));
  if (d < 60) return `${d} ngày`;
  const months = Math.round(d / 30.4);
  if (months < 24) return `${d} ngày (~${months} tháng)`;
  const y = Math.floor(months / 12);
  const m = months % 12;
  return `${d} ngày (~${y} năm${m ? ` ${m} tháng` : ''})`;
}

/**
 * Câu kết quả của một dòng bảng mô phỏng so với ngày thi: { tone: 'early' | 'late' | 'none', text }.
 * `slack_days` do máy chủ tính (dương: sớm hơn ngày thi).
 */
export function simVerdict(option) {
  if (!option || option.date === null || option.date === undefined) {
    return { tone: 'none', text: 'Chưa ước được với số phút này' };
  }
  const s = option.slack_days;
  if (s === null || s === undefined) return { tone: 'none', text: '' };
  if (s >= 0) return { tone: 'early', text: s === 0 ? 'Vừa kịp ngày thi' : `Dự kiến sớm ${daysLabel(s)}` };
  return { tone: 'late', text: `Dự kiến chậm ${daysLabel(-s)}` };
}

/** Vì sao dự báo chưa chắc: theo đúng số ngày đã học, chưa học ngày nào thì không nói «mới học vài ngày». */
function earlyReason(days) {
  if (days === 0) return 'Mình chưa học buổi nào';
  if (days > 0 && days < 14) return `Mình mới học được ${days} ngày`;
  return 'Số lượt ôn đã ghi còn ít';
}

/**
 * Thẻ chiến lược ở đầu màn Lộ trình: ngày thi, ngày dự kiến hoàn thành và một câu nhận định do app soạn
 * từ số liệu (không gọi AI). `null` khi mục tiêu không có ngày thi.
 * Dữ liệu còn ít («Dữ liệu ban đầu») thì không khuyên đổi lớn, chỉ chỉ chỗ thử số phút khác.
 */
export function strategyCard(roadmap) {
  const g = roadmap?.goal;
  if (!g?.exam_date) return null;
  const scope = g.kind === 'jlpt' && g.target_level ? `N${g.target_level}` : '';
  const title = scope ? `Chiến lược JLPT ${scope}` : 'Chiến lược đến ngày thi';
  const what = scope ? `phạm vi kiến thức ${scope}` : 'phạm vi kiến thức của mục tiêu';
  const eta = roadmap.eta?.date ?? null;
  const early = (roadmap.confidence?.level ?? 'initial') !== 'personal';
  const confidence = roadmap.confidence?.label ?? 'Dữ liệu ban đầu';
  if (!eta) {
    return {
      title,
      exam: g.exam_date,
      eta: null,
      tone: 'none',
      gap: '',
      remark: 'Em chưa ước được ngày hoàn thành vì còn thiếu dữ liệu học. Sau vài buổi em sẽ tính lại.',
      confidence,
      late: false,
    };
  }
  const diff = daysUntil(eta, g.exam_date) ?? 0;
  const late = diff > 0;
  const gap = late ? `Muộn ${daysLabel(diff)}` : diff === 0 ? 'Vừa kịp ngày thi' : `Sớm ${daysLabel(-diff)}`;
  let remark;
  if (late) {
    remark = `Nhịp này dự kiến chưa đủ để học và củng cố xong ${what} trước ngày thi.`;
    remark += early
      ? ` ${earlyReason(roadmap.confidence?.study_days)} nên em muốn có thêm dữ liệu trước khi khuyên đổi nhịp.`
      : ' Sếp xem các phương án nhịp học bên dưới trước khi quyết định.';
  } else {
    remark = `Với nhịp hiện tại, ${what} dự kiến học và củng cố xong trước ngày thi. Sếp chỉ cần giữ nhịp.`;
    if (early) remark += ' Số liệu còn ít nên em sẽ xem lại khi sếp học thêm vài tuần.';
  }
  return { title, exam: g.exam_date, eta, tone: late ? 'late' : 'early', gap, remark, confidence, late };
}

/** Câu trạng thái Unit của Lingora Coach trên đường đi (`path.units_status` do máy chủ tính). */
export const UNITS_STATUS = {
  basic: { label: 'Lộ trình cơ bản', text: 'Các chặng đang chia theo thứ tự học của app.' },
  organizing: {
    label: 'Coach đang tổ chức bài học sắp tới',
    text: 'Trong lúc chờ, sếp vẫn học theo lộ trình cơ bản; không cần làm gì thêm.',
  },
  ready: { label: 'Unit do Coach nhóm', text: 'Chặng có tên Unit và năng lực đầu ra là do Coach nhóm từ các mục app đã chọn.' },
  failed: {
    label: 'Lộ trình cơ bản',
    text: 'Lần nhóm Unit gần nhất chưa thành nên sếp tiếp tục theo lộ trình cơ bản. Em sẽ tự thử lại, sếp không cần làm gì.',
  },
};

export function unitsStatus(path) {
  return UNITS_STATUS[path?.units_status] ?? null;
}

/** Dòng nhỏ của Coach (tự xưng «em», gọi người học «sếp») theo nút đang xem. Không gọi AI: chọn theo trạng thái. */
export function coachLine(node, perDay = 0) {
  if (!node) return '';
  if (node.star) return 'Em dùng cột mốc này để ôn lại cả cụm vừa học trước khi sếp đi tiếp.';
  const u = node.unit;
  if (u && node.status === 'done') {
    const left = u.states.total - u.states.solid;
    return u.phase === 'solid'
      ? 'Unit này đã vững. Em vẫn giữ lịch ôn để sếp không quên.'
      : `Sếp đã học hết Unit này. Còn ${left} mục chưa vững, em vẫn xếp ôn trong lúc sếp học tiếp, không cần dừng lại.`;
  }
  if (node.status === 'done') return 'Phần này sếp xong rồi. Em giữ lịch ôn để các mục vững dần.';
  if (node.status === 'current') {
    const span = node.start && node.end ? Math.max(1, (daysUntil(node.end, node.start) ?? 0) + 1) : 0;
    const days = span || (perDay > 0 ? Math.ceil(node.total / perDay) : 0);
    return days > 0
      ? `Em chia phần này vừa sức: ${node.total} mục trong khoảng ${days} ngày. Sếp học đều từng ngày là đủ.`
      : 'Em chia phần này vừa sức. Sếp học đều từng ngày là đủ.';
  }
  return 'Chưa tới lượt. Sếp xem trước được; bài mỗi ngày em vẫn xếp theo thứ tự của lộ trình.';
}

/** Giai đoạn của một Unit (máy chủ tính: còn mục chưa học, đang củng cố, đã vững). */
export const UNIT_PHASE_LABELS = {
  learning: 'Đang học',
  consolidating: 'Đã học hết, đang củng cố',
  solid: 'Đã vững',
};

/**
 * Bốn trạng thái của Unit, có thể giao nhau (vận dụng và ghi nhớ không phải hai bậc nối tiếp):
 * [{ key, label, n, total, note }].
 */
export function unitStateRows(u) {
  if (!u?.states) return [];
  const s = u.states;
  return [
    { key: 'learned', label: 'Đã học', n: s.learned, total: s.total, note: 'đã gặp và trả lời ít nhất một lần' },
    { key: 'consolidating', label: 'Đang củng cố', n: s.consolidating, total: s.total, note: 'đã học, chưa vững hoặc còn lỗ hổng' },
    { key: 'solid', label: 'Đã vững', n: s.solid, total: s.total, note: 'thẻ đã vững theo lịch ôn, không còn lỗ hổng' },
    { key: 'applied', label: 'Đã vận dụng', n: s.applied, total: s.total, note: 'dùng đúng trong câu sau một khoảng nghỉ' },
  ];
}

/** Các cấp trong phạm vi mục tiêu (dễ trước): N5 → cấp đích, cùng luật với máy chủ (`Goal::floor_level`). */
export function scopeLevels(goal) {
  let floor = 5;
  if (goal) {
    if (goal.target_level) floor = goal.target_level;
    else if (goal.self_level) floor = Math.max(1, goal.self_level - 1);
  }
  const out = [];
  for (let l = 5; l >= floor; l--) out.push(l);
  return out;
}

/** Độ phủ chỉ của các cấp trong phạm vi (ẩn N1 khi mục tiêu là N2). */
export function scopeCoverage(coverage, goal) {
  const levels = scopeLevels(goal);
  return (coverage ?? []).filter((c) => levels.includes(c.level));
}

/**
 * Đường mờ khi chưa có lộ trình (chưa khảo sát hoặc bài dò chưa xong): các chương theo phạm vi mục
 * tiêu, nút xám «Sẽ xếp sau bài dò». Cùng hình dạng với `path` của máy chủ.
 */
export function ghostPath(goal, nodesPerChapter = 5) {
  const levels = goal ? scopeLevels(goal) : [5, 4, 3];
  const floor = levels[levels.length - 1];
  const chapters = levels.map((level, i) => ({
    level,
    index: i + 1,
    title: level === floor ? `Chinh phục N${level}` : level === 5 ? 'Nền tảng N5' : level === 4 ? 'Mở rộng N4' : `Nâng cao N${level}`,
    status: i === 0 ? 'current' : 'upcoming',
    ghost: true,
    node_count: nodesPerChapter,
    nodes: Array.from({ length: nodesPerChapter }, (_, k) => ({
      id: `ghost-${level}-${k}`,
      kind: k === nodesPerChapter - 1 ? 'checkpoint' : 'ghost',
      star: k === nodesPerChapter - 1,
      label: 'Sẽ xếp sau bài dò',
      status: 'upcoming',
      total: 0,
      done: 0,
      samples: [],
    })),
  }));
  return { chapters, current_chapter: 0, current_node: null, ghost: true };
}
