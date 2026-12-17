// Buổi 5 phút (Lingora Quick): một chạm là vào học. Máy chủ dựng sẵn gói câu từ nội dung đã lưu
// (không chờ AI); hết gói thì hiện tổng kết buổi và hai lựa chọn «học thêm 5 phút», «xong hôm nay».
//
// Dùng lại toàn bộ logic trả lời của ReviewSession; khác ở chỗ: danh sách thẻ là gói cố định của
// buổi (không tải thêm hàng đợi), mỗi lượt gửi kèm `session_id`, hết gói thì lấy tổng kết.

import { ReviewSession } from './review-session.js';
import { ProbeSession } from './probe-session.js';

export const OUTCOME_MORE = 'more';
export const OUTCOME_DONE = 'done';

/** Số phút ghi trên nhãn buổi học. */
export const QUICK_MINUTES = 5;

/**
 * Chữ số phút ở đầu buổi: gói đủ cỡ ước thì "5 phút"; gói ngắn hơn (hết nội dung để học lúc này)
 * thì số phút ước thật theo thời gian mỗi câu, ví dụ "~2 phút", để nhãn không hứa 5 phút.
 */
/**
 * Nhãn nút «thêm 5 phút» ở màn kết thúc theo `summary.next` của máy chủ: buổi tới chỉ còn củng cố
 * và ôn sớm thì nói rõ là củng cố, để sếp không nghĩ mình đang học bài mới.
 */
export function moreLabel(next) {
  return next?.kind === 'fill' ? 'Củng cố thêm 5 phút' : 'Học thêm 5 phút';
}

export function quickMinutesLabel(total, target, msPerCard) {
  if (!total || !target || total >= target || !(msPerCard > 0)) return `${QUICK_MINUTES} phút`;
  const min = Math.max(1, Math.min(QUICK_MINUTES, Math.round((total * msPerCard) / 60000)));
  return `~${min} phút`;
}

/** Thời gian của một buổi 5 phút (mili giây). */
export const QUICK_MS = QUICK_MINUTES * 60000;

/**
 * Thời gian còn lại của buổi: phần chưa dùng của 5 phút, hoặc số câu còn lại nhân thời gian mỗi câu nếu ít
 * hơn. Nói theo phút vì sếp hẹn với mình 5 phút, không hẹn 30 thẻ.
 */
export function quickTimeLeft(cardsLeft, countedMs, msPerCard) {
  if (!cardsLeft) return '';
  const byTime = Math.max(0, QUICK_MS - countedMs);
  const ms = msPerCard > 0 ? Math.min(byTime, cardsLeft * msPerCard) : byTime;
  return ms < 45000 ? 'sắp xong' : `còn ~${Math.max(1, Math.round(ms / 60000))} phút`;
}

/** Phần trăm đã đi của buổi: theo số câu hoặc theo 5 phút, cái nào gần đích hơn. */
export function quickProgress(answered, total, countedMs) {
  const byCards = total > 0 ? answered / total : 0;
  return Math.round(100 * Math.min(1, Math.max(byCards, countedMs / QUICK_MS)));
}

/**
 * Nhãn mục đích của câu lấp chỗ trống (máy chủ thêm vào khi hết thẻ đến hạn và hết suất mục mới).
 * Cặp «phân biệt» đã có dòng «Phân biệt với …» riêng nên không gắn thêm nhãn.
 */
export const FILL_BADGES = {
  weak: {
    label: 'Củng cố',
    tone: 'ok',
    title: 'Kỹ năng này còn lỗ hổng, ôn thêm để củng cố; lượt đúng hôm nay chưa tính là đã nhớ lâu',
  },
  apply: { label: 'Vận dụng', tone: 'ok', title: 'Dùng mẫu vừa học trong một câu khác' },
  early: { label: 'Ôn sớm', tone: 'warn', title: 'Thẻ chưa đến hạn, ôn sớm để buổi học đủ 5 phút' },
};

/**
 * Gắn cờ `early` ("Ôn sớm") và nhãn mục đích `fill` ({ label, tone, title }) cho các thẻ lấp chỗ
 * trống. `fill` là { card_id: 'weak' | 'contrast' | 'apply' | 'early' }; máy chủ cũ chỉ gửi `earlyIds`.
 */
export function markEarly(cards, earlyIds, fill) {
  const early = new Set(earlyIds ?? []);
  const kinds = fill ?? {};
  return (cards ?? []).map((c) => {
    const kind = kinds[c.card_id] ?? (early.has(c.card_id) ? 'early' : null);
    const badge = kind ? FILL_BADGES[kind] : null;
    if (!kind) return c;
    const out = { ...c, fill_kind: kind };
    if (kind === 'early') out.early = true;
    if (badge) out.fill = badge;
    return out;
  });
}

export class QuickSession extends ReviewSession {
  constructor(opts) {
    super(opts);
    this.sessionId = null;
    this.target = 0;
    this.total = 0;
    // Thời gian mỗi câu máy chủ dùng để ước cỡ gói, và lý do khi gói ngắn hơn cỡ ước.
    this.msPerCard = 0;
    this.shortReason = '';
    // Buổi chỉ gồm thẻ củng cố / ôn sớm: câu máy chủ giải thích (không rút ngắn lộ trình).
    this.fillNote = '';
    this.summary = null;
    // So với hôm qua (lấy từ /progress, không bắt buộc).
    this.vsYesterday = null;
    this.finished = null;
    // Câu dò cho mục «đã biết» (nếu máy chủ gửi kèm gói).
    this.probeSession = null;
  }

  /** Lần tải đầu mở buổi mới; các lần sau (sau lượt bị từ chối) giữ phần còn lại của gói. */
  async fetchCards() {
    if (this.sessionId !== null) return this.cards;
    const s = await this.api.quickStart();
    this.sessionId = s.session_id;
    this.target = s.target;
    this.total = s.cards.length;
    this.msPerCard = s.ms_per_card ?? 0;
    this.shortReason = s.short_reason ?? '';
    this.fillNote = s.fill_note ?? '';
    this.probeSession = new ProbeSession({
      probe: s.probe ?? null,
      api: this.api,
      sessionId: () => this.sessionId,
    });
    this.takeGuided(s.guided);
    return markEarly(s.cards, s.early, s.fill);
  }

  async load() {
    await super.load();
    if (this.sessionId !== null && this.cards.length === 0 && !this.summary) {
      await this.loadSummary();
      this.changed();
    }
  }

  answerExtras() {
    return { session_id: this.sessionId };
  }

  /**
   * Đã đủ 5 phút thì dừng ở câu này; thẻ đến hạn còn lại vẫn nằm trong hàng ôn. Riêng mục vừa giới thiệu
   * mà chưa hỏi thì hỏi nốt, để buổi sau không phải giới thiệu lại.
   */
  async advance() {
    const rest = this.cards.slice(1);
    if (this.countedMs >= QUICK_MS) {
      const keep = rest.filter((c) => c.mode === 'new' && this.introSeen.has(c.item_id));
      this.total -= rest.length - keep.length;
      this.setCards(keep);
    } else {
      this.setCards(rest);
    }
    await this.refillIfEmpty();
  }

  /** Hết gói: lấy tổng kết (không tải thêm thẻ). */
  async refillIfEmpty() {
    if (this.cards.length === 0) await this.loadSummary();
  }

  async afterRejected() {
    await this.refillIfEmpty();
  }

  async loadSummary() {
    if (this.sessionId === null) return;
    try {
      this.summary = await this.api.quickSummary(this.sessionId);
    } catch (e) {
      this.error = e.message;
    }
    try {
      this.vsYesterday = (await this.api.progress()).progress.vs_yesterday ?? null;
    } catch {
      // Phần «so với hôm qua» không bắt buộc cho tổng kết.
    }
  }

  /** Đã hết gói của buổi đang mở. */
  get done() {
    return this.sessionId !== null && this.cards.length === 0;
  }

  /**
   * Kết thúc buổi với lựa chọn của sếp. «Học thêm 5 phút» mở ngay buổi mới.
   * Trả `true` khi đã lưu lựa chọn.
   */
  async finish(outcome) {
    if (this.sessionId === null || this.busy) return false;
    this.busy = true;
    this.error = '';
    this.changed();
    try {
      this.finished = await this.api.quickFinish(this.sessionId, outcome);
    } catch (e) {
      this.error = e.message;
      return false;
    } finally {
      this.busy = false;
      this.changed();
    }
    if (outcome === OUTCOME_MORE) {
      this.sessionId = null;
      this.summary = null;
      this.vsYesterday = null;
      this.finished = null;
      this.probeSession = null;
      this.reviewed = 0;
      this.countedMs = 0;
      this.total = 0;
      this.shortReason = '';
      this.fillNote = '';
      await this.load();
    }
    return true;
  }
}
