// Câu dò «mục đã biết» (Mốc 5): xen vào buổi ôn hoặc buổi 5 phút. Trả lời sai thì máy chủ đưa mục
// đó về lịch học. Ở đây chỉ giữ trạng thái một câu: chờ trả lời → có kết quả → bỏ qua được.

export class ProbeSession {
  /**
   * @param {object} opts
   * @param {object|null} opts.probe  { id, question } từ máy chủ (hoặc null)
   * @param {object} opts.api         cần probeAnswer(id, body)
   * @param {() => number} [opts.now] đồng hồ (mili giây), thay được khi test
   * @param {() => number|null} [opts.sessionId] buổi 5 phút đang mở (nếu có)
   */
  constructor({ probe, api, now = () => Date.now(), sessionId = () => null }) {
    this.probe = probe ?? null;
    this.api = api;
    this.now = now;
    this.sessionId = sessionId;
    this.shownAt = now();
    this.busy = false;
    this.error = '';
    this.result = null;
  }

  /** Còn câu chờ trả lời. */
  get pending() {
    return this.probe !== null && this.result === null;
  }

  /** `choice` null là «Không biết». Trả true khi máy chủ đã nhận. */
  async answer(choice) {
    if (!this.pending || this.busy) return false;
    this.busy = true;
    this.error = '';
    try {
      const body = { choice: choice ?? null, response_ms: Math.max(0, Math.round(this.now() - this.shownAt)) };
      const sid = this.sessionId();
      if (sid !== null && sid !== undefined) body.session_id = sid;
      this.result = await this.api.probeAnswer(this.probe.id, body);
      return true;
    } catch (e) {
      // 409: câu này đã trả lời ở nơi khác; coi như xong để không chặn buổi học.
      if (e.status === 409) {
        this.result = { correct: true, expected: '', reopened: false, already: true };
        return true;
      }
      this.error = e.message;
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Bỏ qua câu dò (không gửi gì): câu vẫn chờ lần sau. */
  dismiss() {
    this.probe = null;
    this.result = null;
  }
}
