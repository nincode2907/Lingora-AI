// Trạng thái một lượt ôn thẻ lật, tách khỏi giao diện để kiểm được bằng `node --test`.
//
// Quy tắc chính: mỗi lần danh sách thẻ đổi (trả lời xong, gỡ thẻ của một từ, tải lại hàng đợi), thẻ
// đang hiện được bắt đầu lại: chưa lật, mốc giờ hiện thẻ mới. Nhờ vậy, khi gỡ thẻ bị máy chủ từ
// chối rồi tải lại mà lần tải lỗi, thẻ kế tiếp không lộ đáp án và thời gian trả lời không tính từ
// lúc hiện thẻ trước.

export class ReviewSession {
  /**
   * @param {object} opts
   * @param {object} opts.api      các hàm queue, answer, drop, known (xem api.js)
   * @param {() => Date} [opts.now]      giờ hiện tại (ghi `shown_at`)
   * @param {() => number} [opts.perf]   đồng hồ đơn điệu, mili giây (đo thời gian trả lời)
   * @param {(s: ReviewSession) => void} [opts.onChange]  gọi mỗi khi trạng thái đổi
   */
  constructor({ api, now = () => new Date(), perf = () => performance.now(), onChange = () => {} }) {
    this.api = api;
    this.now = now;
    this.perf = perf;
    this.onChange = onChange;

    this.cards = [];
    this.loading = true;
    this.busy = false;
    this.error = '';
    // Lần tải gần nhất thất bại: không được báo «đã ôn hết», vì chưa biết hàng đợi thật.
    this.loadFailed = false;
    // Báo nhẹ khi thẻ bị gỡ vì từ đã bị bỏ, đánh dấu «đã biết» hoặc không còn trong danh sách.
    this.notice = '';
    this.nextDue = null;
    this.flipped = false;
    this.reviewed = 0;
    // Lúc thẻ hiện lên: ghi kèm lượt trả lời (thời gian trả lời tính từ đây tới lúc bấm mức).
    this.shownAt = '';
    this.shownPerf = 0;
  }

  get current() {
    return this.cards[0] ?? null;
  }

  changed() {
    this.onChange(this);
  }

  /** Bắt đầu thẻ đang hiện: chưa lật, mốc giờ mới. */
  startCard() {
    this.flipped = false;
    this.shownAt = this.now().toISOString();
    this.shownPerf = this.perf();
  }

  /** Thay danh sách thẻ; thẻ đang hiện luôn được bắt đầu lại. */
  setCards(cards) {
    this.cards = cards;
    this.startCard();
  }

  /** Gỡ mọi thẻ của một mục khỏi danh sách đang giữ. */
  removeItem(itemId) {
    this.setCards(this.cards.filter((c) => c.item_id !== itemId));
  }

  flip() {
    if (!this.current || this.busy) return;
    this.flipped = true;
    this.changed();
  }

  async load() {
    this.loading = true;
    this.error = '';
    this.changed();
    try {
      const q = await this.api.queue();
      this.nextDue = q.next_due;
      this.loadFailed = false;
      this.setCards(q.cards);
    } catch (e) {
      this.error = e.message;
      this.loadFailed = true;
    } finally {
      this.loading = false;
      this.changed();
    }
  }

  /** Hết thẻ trong danh sách thì tải hàng đợi mới. */
  async refillIfEmpty() {
    if (this.cards.length === 0) await this.load();
  }

  async grade(rating) {
    const card = this.current;
    if (!card || this.busy || !this.flipped) return;
    this.busy = true;
    this.error = '';
    this.notice = '';
    this.changed();
    const responseMs = Math.max(0, Math.round(this.perf() - this.shownPerf));
    try {
      await this.api.answer(card.card_id, {
        rating,
        response_ms: responseMs,
        shown_at: this.shownAt,
        exercise_type: 'flip',
      });
      this.reviewed += 1;
      this.setCards(this.cards.slice(1));
      await this.refillIfEmpty();
    } catch (e) {
      if (e.status === 409 || e.status === 404) {
        // Máy chủ không nhận lượt này (từ đã bị bỏ / đã biết ở thiết bị khác, không còn trong danh
        // sách, hoặc thẻ không còn): gỡ mọi thẻ của từ đó (thẻ kế được bắt đầu lại ngay), rồi tải
        // lại hàng đợi từ máy chủ.
        this.notice = e.message;
        this.removeItem(card.item_id);
        await this.load();
      } else {
        this.error = e.message;
      }
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /** «Đã biết» (`known`) hoặc «Bỏ từ này» (`drop`) cho từ của thẻ đang hiện. */
  async setItem(kind) {
    const card = this.current;
    if (!card || this.busy) return;
    this.busy = true;
    this.error = '';
    this.notice = '';
    this.changed();
    try {
      if (kind === 'drop') await this.api.drop(card.item_id);
      else await this.api.known(card.item_id);
      this.removeItem(card.item_id);
      await this.refillIfEmpty();
    } catch (e) {
      this.error = e.message;
    } finally {
      this.busy = false;
      this.changed();
    }
  }
}
