// Buổi 5 phút (Lingora Quick): một chạm là vào học. Máy chủ dựng sẵn gói câu từ nội dung đã lưu
// (không chờ AI); hết gói thì hiện tổng kết buổi và hai lựa chọn «học thêm 5 phút», «xong hôm nay».
//
// Dùng lại toàn bộ logic trả lời của ReviewSession; khác ở chỗ: danh sách thẻ là gói cố định của
// buổi (không tải thêm hàng đợi), mỗi lượt gửi kèm `session_id`, hết gói thì lấy tổng kết.

import { ReviewSession } from './review-session.js';

export const OUTCOME_MORE = 'more';
export const OUTCOME_DONE = 'done';

export class QuickSession extends ReviewSession {
  constructor(opts) {
    super(opts);
    this.sessionId = null;
    this.target = 0;
    this.total = 0;
    this.summary = null;
    this.finished = null;
  }

  /** Lần tải đầu mở buổi mới; các lần sau (sau lượt bị từ chối) giữ phần còn lại của gói. */
  async fetchCards() {
    if (this.sessionId !== null) return this.cards;
    const s = await this.api.quickStart();
    this.sessionId = s.session_id;
    this.target = s.target;
    this.total = s.cards.length;
    return s.cards;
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
      this.finished = null;
      this.reviewed = 0;
      this.total = 0;
      await this.load();
    }
    return true;
  }
}
