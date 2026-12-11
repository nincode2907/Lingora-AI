// Phần thuần của Lingora Coach «người đồng hành»: trạng thái quả cầu, thẻ Hôm nay, màn Coach.
// Không gọi API ở đây để kiểm bằng `node --test`. Số liệu do máy chủ tính; ở đây chỉ chọn và định dạng.

/** Ba loại việc AI của Coach (việc soạn nội dung khác không làm quả cầu «đang phân tích»). */
export const COACH_KINDS = ['coach_session', 'coach_weekly', 'coach_goal', 'coach_daily'];

const isCoachJob = (j) => COACH_KINDS.includes(j?.kind);

/** Các việc của Coach đang thật sự chạy. */
export function runningCoachJobs(jobs) {
  return (jobs?.recent ?? []).filter((j) => isCoachJob(j) && j.status === 'running');
}

/** Việc của Coach đã xếp hàng, chưa lỗi lần nào (chưa chạy). */
function queuedCoachJobs(jobs) {
  return (jobs?.recent ?? []).filter((j) => isCoachJob(j) && j.status === 'pending' && !j.error);
}

/** Có nhận định chưa xem hoặc đề xuất chờ duyệt không. */
export function hasNews(insights, proposals) {
  const unseen = (insights?.items ?? []).some((i) => i.unseen);
  const pending = (proposals?.pending ?? []).length > 0;
  return unseen || pending;
}

/**
 * Trạng thái quả cầu: 'analyzing' | 'new' | 'ready' | 'offline' | 'needs_data' | 'idle'.
 * - analyzing: chỉ khi một việc Coach đang chạy (running), hoặc đang xếp hàng mà máy chủ cũng báo
 *   brief «analyzing». Việc loại khác (soạn từ, kanji…) không tính. Không có việc thì không bao giờ «nghĩ».
 * - offline: brief báo offline (và không có việc Coach nào đang chạy, vì việc chạy được nghĩa là còn kết nối).
 * - needs_data: brief báo chưa đủ dữ liệu.
 * - new: có nhận định chưa xem hoặc đề xuất chờ duyệt (khi quả cầu đang ready/idle/không có brief).
 * - ready / idle: theo brief; không có brief thì idle.
 */
export function orbState(brief, jobs, insights, proposals) {
  if (runningCoachJobs(jobs).length > 0) return 'analyzing';
  const st = brief?.state;
  if (st === 'analyzing' && queuedCoachJobs(jobs).length > 0) return 'analyzing';
  if (st === 'offline') return 'offline';
  if (st === 'needs_data') return 'needs_data';
  if (hasNews(insights, proposals)) return 'new';
  if (st === 'ready') return 'ready';
  return 'idle';
}

/** Trạng thái brief được làm hero: lời do code soạn vẫn đúng khi ngắt codex-server hoặc khi AI đang chạy. */
const HERO_STATES = new Set(['ready', 'offline', 'analyzing']);

const trim = (v) => (typeof v === 'string' ? v.trim() : '');

/** Thứ tự ba lớp lời của thẻ Coach: nhận định, chiến lược, số liệu trực tiếp. */
const LAYER_KEYS = ['insight', 'strategy', 'live'];

/**
 * Các lớp lời của thẻ Coach theo thứ tự: [{ key, text, ai, badge }]. `ai`: lớp do AI viết (nhận định,
 * chiến lược); lớp số liệu (`live`) và lời do code soạn thì không. `badge` chỉ bật ở lớp AI cuối cùng
 * để một thẻ có một nhãn «Lingora Coach soạn». Máy chủ cũ (chưa tách lớp) thì một đoạn `message`.
 */
export function heroLayers(brief) {
  if (!brief) return [];
  let out;
  if (brief.layers && typeof brief.layers === 'object') {
    out = LAYER_KEYS.map((key) => {
      const l = brief.layers[key];
      return { key, text: trim(l?.text), ai: key !== 'live' && l?.source === 'ai', badge: false };
    }).filter((l) => l.text);
  } else {
    const text = trim(brief.message);
    out = text ? [{ key: 'message', text, ai: brief.source === 'ai', badge: false }] : [];
  }
  const lastAi = out.map((l) => l.ai).lastIndexOf(true);
  if (lastAi >= 0) out[lastAi].badge = true;
  return out;
}

/** Brief đủ điều kiện làm hero ở Hôm nay: có lời và không thiếu dữ liệu. Rule hay AI đều được. */
export function briefHero(brief) {
  if (!brief || !HERO_STATES.has(brief.state)) return null;
  return heroLayers(brief).length > 0 ? brief : null;
}

/** Dòng ngày của thẻ Coach: «Thứ Sáu, 11/12 · Ngày 2 · Mới bắt đầu». */
export function heroDateLine(dateLabel, brief) {
  const day = Number(brief?.day_number);
  return [dateLabel, Number.isFinite(day) && day > 0 ? `Ngày ${day}` : '', trim(brief?.learner?.lifecycle_label)]
    .filter(Boolean)
    .join(' · ');
}

/**
 * Thẻ «Nhận xét sau buổi …»: phần nhận định của thẻ AI một ngày trước (máy chủ chỉ trả khi hôm nay
 * chưa có lời AI). { when, title, text, ai } hoặc null.
 */
export function previousOf(brief) {
  const p = brief?.previous;
  const text = trim(p?.text);
  if (!text) return null;
  return { when: trim(p.when) || 'buổi trước', title: trim(p.title), text, ai: p.source === 'ai' };
}

/** Số chip căn cứ tối đa ở thẻ Coach trên Hôm nay (đủ cả trên màn 320px). */
export const HERO_EVIDENCE_MAX = 3;

/**
 * Chip căn cứ hiện ở thẻ Coach: bỏ «Ngày dùng Lingora» (đã có ở dòng ngày «Ngày N»), giữ tối đa
 * HERO_EVIDENCE_MAX chip theo thứ tự máy chủ trả. Đủ căn cứ vẫn xem được ở màn Coach.
 */
export function heroEvidence(brief) {
  const list = Array.isArray(brief?.evidence) ? brief.evidence : [];
  const skip = brief?.day_number ? 'Ngày dùng Lingora' : null;
  return list.filter((e) => e && e.label !== skip).slice(0, HERO_EVIDENCE_MAX);
}

/** Nhãn nút chính của brief; thêm số phút nếu có và chưa nằm trong nhãn. */
export function actionLabel(action) {
  if (!action?.label) return '';
  const label = action.label;
  const mins = Number(action.minutes);
  if (!Number.isFinite(mins) || mins <= 0 || /phút/i.test(label)) return label;
  return `${label} · ${mins} phút`;
}

// ---- Đề xuất ----

export const VERDICT_LABELS = {
  worked: 'hiệu quả',
  mixed: 'chưa rõ',
  no_effect: 'chưa hiệu quả',
  too_early: 'còn sớm để đánh giá',
};

/** «Đề xuất trước: hiệu quả». Verdict lạ hoặc thiếu thì rỗng. */
export function verdictLine(verdict) {
  const v = VERDICT_LABELS[verdict];
  return v ? `Đề xuất trước: ${v}` : '';
}

export const STATUS_LABELS = {
  pending: 'Chờ duyệt',
  accepted: 'Đang áp dụng',
  rejected: 'Đã giữ nguyên',
  expired: 'Hết hạn',
  evaluated: 'Đã đánh giá',
};

export function proposalStatusLabel(status) {
  return STATUS_LABELS[status] ?? status ?? '';
}

export const MIX_KINDS = [
  { key: 'words', label: 'Từ vựng' },
  { key: 'kanji', label: 'Kanji' },
  { key: 'grammar', label: 'Ngữ pháp' },
];

/**
 * Ba đoạn của một thanh tỉ lệ: [{ key, label, value, pct }]. `pct` chuẩn hoá để tổng là 100
 * (đầu vào có thể không đúng 100); tổng bằng 0 thì cả ba là 0.
 */
export function mixSegments(mix) {
  const raw = MIX_KINDS.map((k) => ({ ...k, value: Math.max(0, Number(mix?.[k.key]) || 0) }));
  const total = raw.reduce((a, s) => a + s.value, 0);
  return raw.map((s) => ({ ...s, pct: total ? (s.value / total) * 100 : 0 }));
}

/** Câu đọc cho trình đọc màn hình: «Từ vựng 60%, Kanji 20%, Ngữ pháp 20%». */
export function mixSpeech(mix) {
  return mixSegments(mix)
    .map((s) => `${s.label} ${Math.round(s.pct)}%`)
    .join(', ');
}

/** Dòng tóm tắt thay đổi cho lịch sử: «Từ vựng 60% → 40%, Ngữ pháp 20% → 40%» hoặc câu của phương pháp. */
export function changeSummary(change) {
  if (!change) return '';
  if (change.type === 'method') return change.text ?? '';
  const cur = mixSegments(change.current);
  const next = mixSegments(change.proposed);
  return cur
    .map((c, i) => [c, next[i]])
    .filter(([c, n]) => Math.round(c.pct) !== Math.round(n.pct))
    .map(([c, n]) => `${c.label} ${Math.round(c.pct)}% → ${Math.round(n.pct)}%`)
    .join(', ');
}

/** Các đề xuất đang chờ duyệt và lịch sử (đã quyết định hoặc hết hạn), có thể rỗng. */
export function splitProposals(data) {
  return { pending: data?.pending ?? [], history: data?.history ?? [] };
}

// ---- Tổng kết tuần ----

/** Tỉ lệ nhận cả dạng 0–1 lẫn 0–100, trả về 0–100. */
const asPercent = (v) => (Math.abs(v) <= 1 ? v * 100 : v);

/** Giá trị của một chỉ số tuần: percent (nhận cả 0–1 lẫn 0–100), seconds, days, count. */
export function formatMetric(value, unit) {
  if (value === null || value === undefined || !Number.isFinite(Number(value))) return '—';
  const v = Number(value);
  switch (unit) {
    case 'percent':
      return `${Math.round(asPercent(v))}%`;
    case 'seconds': {
      if (v < 60) return `${Math.round(v)} giây`;
      const m = Math.floor(v / 60);
      const s = Math.round(v % 60);
      return s ? `${m} phút ${s} giây` : `${m} phút`;
    }
    case 'days':
      return `${Math.round(v)} ngày`;
    default:
      return `${Math.round(v).toLocaleString('vi-VN')}`;
  }
}

/**
 * Hướng đổi của một chỉ số: { tone: 'good' | 'bad' | 'flat', text }.
 * `better` là 'up' hoặc 'down' (code đã tính); tăng mà better='down' là xấu đi.
 */
export function metricChange(m) {
  let prev = m?.prev == null ? NaN : Number(m.prev);
  let cur = m?.cur == null ? NaN : Number(m.cur);
  if (!Number.isFinite(prev) || !Number.isFinite(cur)) return { tone: 'flat', text: '' };
  if (m.unit === 'percent') {
    prev = asPercent(prev);
    cur = asPercent(cur);
  }
  const diff = cur - prev;
  if (Math.round(diff * 10) === 0) return { tone: 'flat', text: 'giữ nguyên' };
  const up = diff > 0;
  const good = (m.better ?? 'up') === 'up' ? up : !up;
  const mag = Math.abs(diff);
  const shown = m.unit === 'percent' ? `${Math.round(mag)} điểm %` : formatMetric(mag, m.unit);
  return { tone: good ? 'good' : 'bad', text: `${up ? '▲' : '▼'} ${shown}` };
}

/** «Tuần từ 07/12»; ngày sai dạng thì rỗng. */
export function weekLabel(weekStart) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(weekStart ?? '');
  return m ? `Tuần từ ${m[3]}/${m[2]}` : '';
}

// ---- Nhận định ----

export const INSIGHT_KINDS = {
  strength: 'Điểm mạnh',
  weakness: 'Cần chú ý',
  habit: 'Thói quen',
  method: 'Cách học',
  progress: 'Tiến bộ',
};

export const INSIGHT_EVENTS = {
  session: 'sau buổi học',
  weekly: 'tổng kết tuần',
  milestone: 'đạt cột mốc',
  goal: 'đổi mục tiêu',
};

export const insightKind = (k) => INSIGHT_KINDS[k] ?? 'Nhận định';
export const insightEvent = (e) => INSIGHT_EVENTS[e] ?? '';

/** Có nhận định chưa xem để gọi POST /coach/insights/seen một lần không. */
export function hasUnseen(insights) {
  return (insights?.items ?? []).some((i) => i.unseen);
}

// ---- Trí nhớ ----

const MEMORY_GROUPS = [
  ['strengths', 'Điểm mạnh'],
  ['weaknesses', 'Điểm cần chú ý'],
  ['habits', 'Thói quen'],
  ['methods_worked', 'Cách học đã hiệu quả'],
  ['methods_not_worked', 'Cách học chưa hiệu quả'],
];

/** Các nhóm trí nhớ không rỗng, theo thứ tự cố định: [{ key, title, items: [{text, evidence}] }]. */
export function memorySections(profile) {
  if (!profile) return [];
  return MEMORY_GROUPS.map(([key, title]) => ({ key, title, items: profile[key] ?? [] })).filter((g) => g.items.length > 0);
}

// ---- Ba chỉ số đầu màn Coach ----

/**
 * Ba số thật; chỉ số nào không có dữ liệu thì bỏ.
 * - điểm yếu đã có căn cứ: số mục «weaknesses» trong trí nhớ (máy chủ chỉ ghi khi đủ căn cứ);
 * - số phút gợi ý: `brief.action.minutes`;
 * - cột mốc kế: số mục (từ + kanji + ngữ pháp) của cột mốc kế tiếp trong lộ trình, kèm số ngày.
 * `roadmap` là phản hồi của /roadmap (có thể null).
 */
export function coachStats(brief, memory, roadmap) {
  const out = [];
  const weak = memory?.profile?.weaknesses;
  if (Array.isArray(weak) && weak.length > 0) {
    out.push({ key: 'weak', label: 'Điểm yếu đã có căn cứ', value: String(weak.length), sub: '' });
  }
  const mins = Number(brief?.action?.minutes);
  if (Number.isFinite(mins) && mins > 0) {
    out.push({ key: 'minutes', label: 'Phút gợi ý hôm nay', value: String(Math.round(mins)), sub: '' });
  }
  const ms = roadmap?.roadmap?.milestone ?? roadmap?.milestone ?? null;
  if (ms) {
    const n = (Number(ms.words) || 0) + (Number(ms.grammar) || 0) + (Number(ms.kanji) || 0);
    if (n > 0) {
      const days = Number(ms.days);
      out.push({
        key: 'milestone',
        label: 'Mục của cột mốc kế',
        value: String(n),
        sub: Number.isFinite(days) && days >= 0 ? `trong ${days} ngày` : '',
      });
    }
  }
  return out;
}
