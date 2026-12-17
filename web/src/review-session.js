// Trạng thái một lượt ôn, tách khỏi giao diện để kiểm được bằng `node --test`.
//
// Mỗi thẻ có dạng bài do máy chủ chọn (`card.exercise.type`):
//   - `flip`: lật thẻ rồi tự chấm bằng 4 nút (`grade`);
//   - `choice`: chọn một nghĩa (`choose`), máy chủ chấm;
//   - `kana_input`: gõ cách đọc bằng kana (`type`), máy chủ chấm;
//   - thẻ ngữ pháp («dùng trong câu»): `choice` (`choose`), `cloze` (`fill`), `ordering` (`arrange`),
//     `matching` (`match`); gửi kèm `exercise_id` (và `recheck_id` nếu là câu kiểm tra lại), máy chủ
//     chấm ngay, không chờ AI.
// Câu do máy chủ chấm hiện kết quả (`feedback`) và chờ bấm «Tiếp» (`next`) mới sang thẻ kế.
//
// Quy tắc chính: mỗi lần danh sách thẻ đổi (trả lời xong, gỡ thẻ của một mục, tải lại hàng đợi), thẻ
// đang hiện được bắt đầu lại: chưa lật, chưa có kết quả, mốc giờ hiện thẻ mới. Nhờ vậy, khi gỡ thẻ
// bị máy chủ từ chối rồi tải lại mà lần tải lỗi, thẻ kế tiếp không lộ đáp án và thời gian trả lời
// không tính từ lúc hiện thẻ trước.

import { introBatch, labelOf, skillWord } from './lesson-intro.js';

export const EXERCISE_FLIP = 'flip';
export const EXERCISE_CHOICE = 'choice';
export const EXERCISE_KANA = 'kana_input';
export const EXERCISE_CLOZE = 'cloze';
export const EXERCISE_ORDERING = 'ordering';
export const EXERCISE_MATCHING = 'matching';
export const EXERCISE_CORRECTION = 'correction';
export const EXERCISE_CONJUGATION = 'conjugation';
export const EXERCISE_SITUATION = 'situation';
/** Mỗi câu tính tối đa 60 giây khi đo thời gian học (như máy chủ). */
export const MAX_COUNTED_MS = 60000;
/** Một trang giới thiệu tính tối đa chừng này vào thời gian học (như `memory::MAX_INTRO_MS`). */
export const MAX_INTRO_MS = 5 * 60000;
/** Số thẻ tối đa máy chủ gửi trong một lần tải hàng đợi (như `QUEUE_LIMIT` của máy chủ). */
export const QUEUE_LIMIT = 50;
/** Số câu dò tối đa trong một lượt ôn (như `probe::PROBES_PER_SESSION` của máy chủ). */
export const MAX_PROBES_PER_SESSION = 2;

/** Dạng bài của một thẻ (thẻ cũ không có `exercise` thì là thẻ lật). */
export function exerciseType(card) {
  return card?.exercise?.type ?? EXERCISE_FLIP;
}

/**
 * Trường gửi kèm với bài ngữ pháp: id bài đã lưu, id câu kiểm tra lại và (nếu là bước đối chiếu cặp
 * dễ nhầm) id mẫu kia.
 */
export function grammarExtras(card) {
  const ex = card?.exercise;
  const out = {};
  if (ex?.exercise_id != null) out.exercise_id = ex.exercise_id;
  if (ex?.recheck_id != null) out.recheck_id = ex.recheck_id;
  if (card?.contrast_with?.item_id != null) out.contrast_with = card.contrast_with.item_id;
  return out;
}

/** Số gợi ý tối đa của một câu (như `memory::MAX_HINT_STEPS` của máy chủ). */
export const MAX_HINT_STEPS = 2;

/** Số gợi ý máy chủ có cho thẻ này (thẻ lật không có thang gợi ý). */
export function hintStepsOf(card) {
  if (!card || exerciseType(card) === EXERCISE_FLIP) return 0;
  return Math.min(MAX_HINT_STEPS, Math.max(0, Number(card.exercise?.hint_steps) || 0));
}

/**
 * Câu vừa chấm có được bấm «Em đoán thôi» không: câu máy chấm đúng, còn được tính là nhớ (chưa
 * «Quên»: không xem đáp án, gợi ý không lộ đáp án), chưa sửa. Thẻ lật đã có 4 nút nên không có.
 */
export function canMarkGuessed(fb) {
  return Boolean(
    fb &&
      fb.correct &&
      !fb.gaveUp &&
      !fb.overridden &&
      !fb.guessed &&
      fb.logId != null &&
      fb.exerciseType !== EXERCISE_FLIP &&
      fb.rating !== 'again',
  );
}

/**
 * Câu vừa chấm có báo «Bài này có vấn đề?» được không: chỉ bài ngữ pháp đã lưu (có `exerciseId`), đã
 * ghi lượt trả lời, chưa báo.
 */
export function canReportExercise(fb) {
  return Boolean(fb && fb.logId != null && fb.exerciseId != null && !fb.reported);
}

/** Tham số hỏi gợi ý của một thẻ (bài đã lưu hoặc mẫu kia của bước đối chiếu). */
export function hintParams(card, step) {
  const out = { step };
  const ex = card?.exercise;
  if (ex?.exercise_id != null) out.exercise_id = ex.exercise_id;
  if (card?.contrast_with?.item_id != null) out.contrast_with = card.contrast_with.item_id;
  return out;
}

/** Khoá của một bài có hướng dẫn: bản kế hoạch và bước. */
export function guidedKey(g) {
  return `${g.plan_id}:${g.step}`;
}

/**
 * Các bài có hướng dẫn sẵn sàng: chưa đưa ra lần nào trong lượt, và mọi mục cần giới thiệu trước
 * (`after_intro_of`) đều đã giới thiệu (hay sếp đã bảo kiểm tra luôn).
 */
export function guidedReady(all, seen, taken) {
  return (all ?? []).filter(
    (g) => !taken.has(guidedKey(g)) && (g.after_intro_of ?? []).every((id) => seen.has(id)),
  );
}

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
    // Báo nhẹ khi thẻ bị gỡ vì mục đã bị bỏ, đánh dấu «đã biết» hoặc không còn trong danh sách.
    this.notice = '';
    // Nhắc gõ lại ngay dưới câu: đúng từ mà chưa đúng dạng (máy chủ chưa ghi lượt).
    this.nudge = '';
    this.nextDue = null;
    // Số thẻ lúc vào buổi. Làm hết số đó là xong buổi; thẻ tới lượt thêm trong lúc học (thẻ học lại sau
    // vài phút, phần vượt một lượt tải) chỉ được đếm vào `extra`, sếp bấm mới học tiếp.
    this.planned = 0;
    this.extra = 0;
    // Câu dò cho mục «đã biết» do máy chủ xen vào hàng đợi (Mốc 5). Giữ mọi câu đã nhận trong lượt
    // (kể cả câu đã trả lời) để lần tải lô thẻ sau không chèn quá MAX_PROBES_PER_SESSION câu.
    this.probes = [];
    this.flipped = false;
    // Kết quả câu do máy chủ chấm: { correct, expected, given }.
    this.feedback = null;
    // Thang gợi ý của thẻ đang hiện: các gợi ý đã mở (theo thứ tự), đang hỏi máy chủ, lỗi.
    this.hints = { shown: [], loading: false, error: '' };
    this.reviewed = 0;
    // Thời gian học của lượt này (mili giây, mỗi câu tối đa 60 giây), cho tổng kết cuối lượt.
    this.countedMs = 0;
    // Lúc thẻ hiện lên: ghi kèm lượt trả lời (thời gian trả lời tính từ đây tới lúc trả lời).
    this.shownAt = '';
    this.shownPerf = 0;
    // Daily Classroom: kiến thức mới được giới thiệu trước khi hỏi. `introSeen` là các mục đã giới
    // thiệu (hoặc sếp bảo «kiểm tra luôn») trong buổi; `introList` là lô đang giới thiệu, `introAt` là
    // trang đang xem. Trong lúc giới thiệu chưa tính giờ trả lời.
    this.introSeen = new Set();
    this.introList = [];
    this.introAt = 0;
    // Lúc trang giới thiệu đang xem hiện lên (đồng hồ đơn điệu): đo thời gian giảng (C1). Chỉ tính lúc app
    // đang hiện: chuyển tab hay tắt màn hình thì tạm dừng (`introPausedAt`), phần dừng cộng vào `introAway`.
    this.introPerf = 0;
    this.introPausedAt = 0;
    this.introAway = 0;
    // Sổ ghi của buổi cho bản tổng kết kiến thức: mục mới đã luyện, câu can thiệp tự làm đúng.
    this.log = { learned: [], fixed: [] };
    // C4 · Luyện có hướng dẫn: bài do máy chủ dựng từ kế hoạch dạy (`guided`), chạy ngay sau lô giới
    // thiệu có các mục của bài. `guidedTaken` là các bài đã đưa ra (làm hay bỏ qua đều không đưa lại
    // trong lượt); `guidedList` là các bài đang luyện, `guidedAt` là bài đang hiện.
    this.guided = [];
    this.guidedTaken = new Set();
    this.guidedList = [];
    this.guidedAt = 0;
    this.guidedFeedback = null;
    this.guidedError = '';
    this.guidedPerf = 0;
  }

  /** Bài luyện có hướng dẫn đang hiện: { ex, index, total, feedback, error } hoặc null. */
  get guidedView() {
    const ex = this.guidedList[this.guidedAt];
    if (!ex) return null;
    return {
      ex,
      index: this.guidedAt,
      total: this.guidedList.length,
      feedback: this.guidedFeedback,
      error: this.guidedError,
    };
  }

  /** Nhận thêm bài có hướng dẫn từ một lần tải (bỏ bài đã có). */
  takeGuided(list) {
    for (const g of list ?? []) {
      if (!this.guided.some((o) => guidedKey(o) === guidedKey(g))) this.guided.push(g);
    }
  }

  /**
   * Hết một lô giới thiệu: các bài có hướng dẫn mà mục cần giới thiệu đều đã giới thiệu thì chạy ngay.
   * Trả `true` khi có bài để luyện.
   */
  prepareGuided() {
    this.guidedList = guidedReady(this.guided, this.introSeen, this.guidedTaken);
    for (const g of this.guidedList) this.guidedTaken.add(guidedKey(g));
    this.guidedAt = 0;
    this.startGuided();
    return this.guidedList.length > 0;
  }

  startGuided() {
    this.guidedFeedback = null;
    this.guidedError = '';
    this.guidedPerf = this.perf();
  }

  /**
   * Trả lời bài có hướng dẫn đang hiện. Máy chủ chấm và ghi riêng: không phải lượt trả lời của thẻ,
   * không đổi lịch ôn. Thời gian làm tính vào thời gian học của lượt.
   */
  async guidedAnswer(response) {
    const ex = this.guidedList[this.guidedAt];
    if (!ex || this.guidedFeedback || this.busy) return;
    const responseMs = Math.max(0, Math.round(this.perf() - this.guidedPerf));
    this.busy = true;
    this.guidedError = '';
    this.changed();
    try {
      this.guidedFeedback = await this.api.guidedAnswer({
        plan_id: ex.plan_id,
        step: ex.step,
        response_ms: responseMs,
        ...response,
      });
      this.countedMs += Math.min(responseMs, MAX_COUNTED_MS);
    } catch (e) {
      this.guidedError = e.message;
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /** Sang bài có hướng dẫn kế; hết thì vào câu hỏi của thẻ (bước kiểm độc lập). */
  guidedNext() {
    if (!this.guidedList.length) return;
    this.guidedAt += 1;
    if (this.guidedAt >= this.guidedList.length) {
      this.guidedList = [];
      this.guidedAt = 0;
      this.startCard();
    } else {
      this.startGuided();
    }
    this.changed();
  }

  /** Bỏ phần luyện có hướng dẫn còn lại: vào câu hỏi ngay. */
  guidedSkip() {
    this.guidedList = [];
    this.guidedAt = 0;
    this.guidedFeedback = null;
    this.startCard();
    this.changed();
  }

  /** Trang giới thiệu đang hiện: { card, index, total } hoặc null. */
  get intro() {
    const card = this.introList[this.introAt];
    return card ? { card, index: this.introAt, total: this.introList.length } : null;
  }

  /** Dựng lô giới thiệu cho đầu hàng đợi (nếu thẻ đầu là kiến thức mới chưa giới thiệu). */
  prepareIntro() {
    this.introList = introBatch(this.cards, this.introSeen);
    this.introAt = 0;
    this.restartIntroClock();
  }

  restartIntroClock() {
    this.introPerf = this.perf();
    this.introPausedAt = 0;
    this.introAway = 0;
  }

  /** App bị ẩn (`true`) hay hiện lại (`false`): dừng hoặc chạy tiếp đồng hồ của trang giới thiệu. */
  setHidden(hidden) {
    if (hidden && !this.introPausedAt) this.introPausedAt = this.perf();
    else if (!hidden && this.introPausedAt) {
      this.introAway += this.perf() - this.introPausedAt;
      this.introPausedAt = 0;
    }
  }

  /** Thời gian trang giới thiệu hiện tại đã ở trên màn hình khi app đang hiện (mili giây). */
  introActiveMs() {
    const end = this.introPausedAt || this.perf();
    return Math.max(0, Math.round(end - this.introPerf - this.introAway));
  }

  /**
   * Ghi thời gian sếp xem trang giới thiệu vừa xong (máy chủ dùng để dự kiến thời gian học mới; không
   * phải lượt trả lời, không đụng lịch ôn). Cũng tính vào thời gian học của lượt. Lỗi mạng thì bỏ qua.
   */
  recordIntro(card, skipped = false) {
    const ms = this.introActiveMs();
    this.countedMs += Math.min(ms, MAX_INTRO_MS);
    if (typeof this.api.intro === 'function') {
      Promise.resolve()
        .then(() => this.api.intro(card.item_id, ms, skipped))
        .catch(() => {});
    }
  }

  /**
   * Sang trang giới thiệu kế («Em hiểu rồi») hoặc bỏ phần giới thiệu của mục này («Em biết rồi, kiểm
   * tra luôn»). Hết lô thì vào luyện: thẻ đầu được bắt đầu lại để giờ trả lời tính từ lúc thấy câu hỏi.
   */
  introNext() {
    const cur = this.introList[this.introAt];
    if (!cur) return;
    this.recordIntro(cur);
    this.introSeen.add(cur.item_id);
    this.introAt += 1;
    this.restartIntroClock();
    if (this.introAt >= this.introList.length) {
      this.introList = [];
      this.introAt = 0;
      // Có bài luyện có hướng dẫn thì làm trước; giờ trả lời của thẻ tính khi vào câu hỏi.
      if (!this.prepareGuided()) this.startCard();
    }
    this.changed();
  }

  /** Bỏ cả lô giới thiệu còn lại: vào luyện ngay. */
  introSkipAll() {
    // Trang đang xem được ghi là “bỏ qua” (thời gian vẫn là thời gian học); các trang chưa mở thì không ghi.
    const cur = this.introList[this.introAt];
    if (cur) this.recordIntro(cur, true);
    for (const c of this.introList.slice(this.introAt)) this.introSeen.add(c.item_id);
    this.introList = [];
    this.introAt = 0;
    // Sếp chọn kiểm tra luôn: bỏ cả phần luyện có hướng dẫn của các mục này (không đưa lại trong lượt).
    for (const g of guidedReady(this.guided, this.introSeen, this.guidedTaken)) this.guidedTaken.add(guidedKey(g));
    this.startCard();
    this.changed();
  }

  /** Ghi một lượt trả lời vào sổ của buổi (cho bản tổng kết kiến thức). */
  note(card, correct, hinted) {
    const label = labelOf(card);
    if (!label) return;
    if (card.mode === 'new' && !this.log.learned.some((x) => x.item_id === card.item_id)) {
      this.log.learned.push(label);
    }
    if (card.mode === 'intervene') {
      const at = this.log.fixed.findIndex((x) => x.item_id === card.item_id);
      if (correct && !hinted && at < 0) this.log.fixed.push({ ...label, skill: skillWord(card.intervene?.skill ?? card.skill) });
      if (!correct && at >= 0) this.log.fixed.splice(at, 1);
    }
  }

  get current() {
    return this.cards[0] ?? null;
  }

  /** Lời ở màn kết thúc khi còn thẻ tới lượt; rỗng khi không còn. */
  get extraNote() {
    if (!this.extra) return '';
    return this.planned >= QUEUE_LIMIT
      ? `Sếp vừa xong một lượt ${this.planned} thẻ. Vẫn còn thẻ đến hạn, học tiếp lúc nào cũng được.`
      : `Sếp đã xong số thẻ của buổi này. Trong lúc học có thêm ${this.extra} thẻ tới lượt, thường là thẻ hẹn hỏi lại sau vài phút.`;
  }

  /** Số phút đã học trong lượt này, làm tròn lên (có học thì ít nhất 1 phút). */
  get minutesStudied() {
    return Math.ceil(this.countedMs / 60000);
  }

  changed() {
    this.onChange(this);
  }

  /** Bắt đầu thẻ đang hiện: chưa lật, chưa có kết quả, mốc giờ mới. */
  startCard() {
    this.flipped = false;
    this.feedback = null;
    this.nudge = '';
    this.hints = { shown: [], loading: false, error: '' };
    this.shownAt = this.now().toISOString();
    this.shownPerf = this.perf();
  }

  /** Thay danh sách thẻ; thẻ đang hiện luôn được bắt đầu lại. */
  setCards(cards) {
    this.cards = cards;
    this.prepareIntro();
    this.startCard();
  }

  /** Gỡ mọi thẻ của một mục khỏi danh sách đang giữ. */
  removeItem(itemId) {
    this.setCards(this.cards.filter((c) => c.item_id !== itemId));
  }

  /**
   * Sếp vừa sửa nghĩa tiếng Việt của một từ ngay trên thẻ: mọi thẻ của từ đó trong phiên hiện nghĩa
   * mới. Không bắt đầu lại thẻ đang hiện (vẫn lật, mốc giờ giữ nguyên). Câu «chọn nghĩa» sắp tới
   * của từ đó giữ dạng bài: phương án đúng cũ được thay bằng nghĩa mới (máy chủ chấm theo nghĩa mới).
   * Không thay được (nghĩa mới rỗng hoặc trùng một phương án nhiễu) thì chuyển sang thẻ lật.
   */
  updateMeaning(itemId, value) {
    const current = this.current;
    this.cards = this.cards.map((c) => {
      if (c.item_id !== itemId || !c.word) return c;
      const next = { ...c, word: { ...c.word, meanings_vi: { value, origin: 'manual' } } };
      if (c !== current && exerciseType(c) === EXERCISE_CHOICE) {
        const old = c.word.meanings_vi?.value?.[0];
        const all = Array.isArray(value) ? value : [];
        const fresh = all[0];
        const options = c.exercise.options ?? [];
        // Cùng cách so với máy chủ: bỏ khoảng trắng hai đầu, không phân biệt hoa thường.
        const norm = (s) => String(s).trim().toLowerCase();
        const at = old == null ? -1 : options.findIndex((o) => norm(o) === norm(old));
        const allNorm = all.map(norm);
        // Máy chủ chấm đúng với mọi nghĩa đã lưu: phương án nhiễu nào trùng một nghĩa nào cũng không dùng được.
        if (!fresh || at < 0 || options.some((o, i) => i !== at && allNorm.includes(norm(o)))) {
          delete next.exercise;
        } else {
          next.exercise = { ...c.exercise, options: options.map((o, i) => (i === at ? fresh : o)) };
        }
      }
      return next;
    });
    this.changed();
  }

  /** Còn gợi ý chưa mở cho thẻ đang hiện. */
  get hintsRemaining() {
    return Math.max(0, hintStepsOf(this.current) - this.hints.shown.length);
  }

  /**
   * Xin gợi ý kế tiếp (bước 1, rồi bước 2): máy chủ trả từ dữ liệu đã lưu hoặc do code tính, không
   * gọi AI. Mở gợi ý nào thì lượt trả lời sau đó mang `hints_used` và chỉ được «Khó» (máy chủ chấm).
   */
  async requestHint() {
    const card = this.current;
    if (!card || this.feedback || this.busy || this.hints.loading || this.hintsRemaining === 0) return;
    this.hints = { ...this.hints, loading: true, error: '' };
    this.changed();
    try {
      const h = await this.api.hint(card.card_id, hintParams(card, this.hints.shown.length + 1));
      // Thẻ đã đổi trong lúc chờ: bỏ kết quả này.
      if (this.current !== card) return;
      this.hints = { shown: [...this.hints.shown, h], loading: false, error: '' };
    } catch (e) {
      if (this.current !== card) return;
      this.hints = { ...this.hints, loading: false, error: e.message };
    } finally {
      this.changed();
    }
  }

  /** «Xem đáp án»: tính là «Quên». Chỉ với câu có thang gợi ý (không phải thẻ lật). */
  async revealAnswer() {
    const card = this.current;
    if (!card || this.feedback || exerciseType(card) === EXERCISE_FLIP) return;
    await this.submit(card, { gave_up: true }, exerciseType(card));
  }

  flip() {
    if (!this.current || this.busy || exerciseType(this.current) !== EXERCISE_FLIP) return;
    this.flipped = true;
    this.changed();
  }

  /** Lấy danh sách thẻ từ máy chủ. Lớp con (buổi 5 phút) đổi chỗ này. */
  async fetchCards() {
    const q = await this.api.queue();
    this.nextDue = q.next_due;
    // Mỗi lần tải máy chủ cấp lại tới 2 câu chưa trả lời; cả lượt chỉ nhận tối đa 2 câu khác nhau.
    const fresh = (q.probes ?? []).filter((p) => !this.probes.some((o) => o.id === p.id));
    this.probes = [...this.probes, ...fresh].slice(0, MAX_PROBES_PER_SESSION);
    this.takeGuided(q.guided);
    return q.cards;
  }

  async load({ only = null } = {}) {
    this.loading = true;
    this.error = '';
    this.changed();
    try {
      const all = await this.fetchCards();
      const cards = only ? all.filter((c) => only.has(c.card_id)) : all;
      this.loadFailed = false;
      this.extra = only ? all.length - cards.length : 0;
      if (!only) this.planned = cards.length;
      this.setCards(cards);
    } catch (e) {
      this.error = e.message;
      this.loadFailed = true;
    } finally {
      this.loading = false;
      this.changed();
    }
  }

  /** Hết thẻ của buổi: hỏi máy chủ còn thẻ nào tới lượt không, chỉ để đếm, không tự nối thêm vào buổi. */
  async refillIfEmpty() {
    if (this.cards.length > 0) return;
    this.loading = true;
    this.error = '';
    this.changed();
    try {
      const q = await this.api.queue();
      this.nextDue = q.next_due;
      this.extra = q.cards.length;
      this.loadFailed = false;
    } catch (e) {
      this.error = e.message;
      this.loadFailed = true;
    } finally {
      this.loading = false;
      this.changed();
    }
  }

  /** Trường thêm vào mỗi lượt trả lời (buổi 5 phút thêm `session_id`). */
  answerExtras() {
    return {};
  }

  /** Thẻ lật: chấm bằng nút again, hard, good, easy (phải lật trước). */
  async grade(rating) {
    const card = this.current;
    if (!card || !this.flipped || exerciseType(card) !== EXERCISE_FLIP) return;
    await this.submit(card, { rating }, EXERCISE_FLIP);
  }

  /** «Chọn nghĩa»: gửi phương án đã chọn. */
  async choose(option) {
    const card = this.current;
    const type = exerciseType(card);
    if (!card || this.feedback || (type !== EXERCISE_CHOICE && type !== EXERCISE_SITUATION)) return;
    await this.submit(card, { choice: option }, type);
  }

  /** «Gõ cách đọc»: gửi chữ đã gõ (không rỗng). */
  async type(text) {
    const card = this.current;
    const typed = String(text ?? '').trim();
    if (!card || this.feedback || !typed || exerciseType(card) !== EXERCISE_KANA) return;
    await this.submit(card, { typed }, EXERCISE_KANA);
  }

  /** «Điền chỗ trống»: gửi chữ đã gõ (không rỗng). */
  async fill(text) {
    const card = this.current;
    const typed = String(text ?? '').trim();
    const type = exerciseType(card);
    if (!card || this.feedback || !typed || (type !== EXERCISE_CLOZE && type !== EXERCISE_CONJUGATION)) return;
    await this.submit(card, { typed }, type);
  }

  /** «Sửa câu sai»: gửi mảnh sếp cho là sai và chữ sửa lại (không rỗng). */
  async correct(piece, text) {
    const card = this.current;
    const typed = String(text ?? '').trim();
    if (!card || this.feedback || !typed || !Number.isInteger(piece)) return;
    if (exerciseType(card) !== EXERCISE_CORRECTION) return;
    await this.submit(card, { piece, typed }, EXERCISE_CORRECTION);
  }

  /** «Sắp xếp câu»: gửi dãy chỉ số các mảnh theo thứ tự đã ghép (phải đủ mảnh). */
  async arrange(order) {
    const card = this.current;
    if (!card || this.feedback || !Array.isArray(order) || order.length === 0) return;
    if (exerciseType(card) !== EXERCISE_ORDERING) return;
    await this.submit(card, { order }, EXERCISE_ORDERING);
  }

  /** «Ghép cặp»: gửi các cặp [vế trái, vế phải] (phải ghép đủ). */
  async match(pairs) {
    const card = this.current;
    if (!card || this.feedback || !Array.isArray(pairs) || pairs.length === 0) return;
    if (exerciseType(card) !== EXERCISE_MATCHING) return;
    await this.submit(card, { pairs }, EXERCISE_MATCHING);
  }

  async submit(card, payload, exercise) {
    if (this.busy) return;
    this.busy = true;
    this.error = '';
    this.notice = '';
    this.nudge = '';
    this.changed();
    const responseMs = Math.max(0, Math.round(this.perf() - this.shownPerf));
    try {
      const hinted = exercise === EXERCISE_FLIP ? {} : { hints_used: this.hints.shown.length };
      const out = await this.api.answer(card.card_id, {
        ...payload,
        ...hinted,
        response_ms: responseMs,
        shown_at: this.shownAt,
        exercise_type: exercise,
        ...grammarExtras(card),
        ...this.answerExtras(),
      });
      this.reviewed += 1;
      this.countedMs += Math.min(responseMs, MAX_COUNTED_MS);
      // Thẻ lật: «Được», «Dễ» là tự nhớ được; câu máy chủ chấm: theo kết quả, có gợi ý thì không tính.
      const ok = exercise === EXERCISE_FLIP ? payload.rating === 'good' || payload.rating === 'easy' : Boolean(out?.correct);
      this.note(card, ok && !payload.gave_up, (hinted.hints_used ?? 0) > 0);
      if (exercise === EXERCISE_FLIP) {
        await this.advance();
      } else {
        this.feedback = {
          correct: Boolean(out?.correct),
          expected: out?.expected ?? '',
          // "Chọn nghĩa": danh sách nghĩa đúng (một nghĩa có thể chứa "; ", nên không tách chuỗi `expected`).
          expectedList: Array.isArray(out?.expected_list) ? out.expected_list : null,
          given: payload.choice ?? payload.typed ?? '',
          // Dùng gợi ý thì đúng chỉ được «Khó»; xem đáp án là «Quên» (máy chủ chấm).
          hintsUsed: hinted.hints_used ?? 0,
          gaveUp: Boolean(payload.gave_up),
          rating: out?.rating ?? null,
          // Gợi ý tiếng Việt đã lưu (không đi kèm bài lúc hỏi) và ghi chú đối chiếu đã lưu.
          hintVi: out?.hint_vi ?? '',
          contrastNote: out?.contrast_note ?? '',
          // Lời phản hồi ngắn cho đúng bài vừa làm (soạn kèm bài, lưu sẵn; bài cũ có thể chưa có).
          feedbackVi: out?.feedback_vi ?? '',
          // Bài sửa câu sai: vì sao câu gốc sai (AI ghi khi soạn; bài cũ không có).
          errorReasonVi: out?.error_reason_vi ?? '',
          offTarget: Boolean(out?.off_target),
          // Đúng nhưng gợi ý đã lộ một phần đáp án: máy chủ chấm «Quên» (chưa tính là tự nhớ).
          hintRevealed: Boolean(out?.hint_revealed),
          // Chấm sai thì máy chủ đã ghi «câu sai» (AI phân tích ở nền); `logId` để «tính là đúng».
          logId: out?.log_id ?? null,
          mistakeId: out?.mistake_id ?? null,
          exerciseType: exercise,
          // Trả lời đã gửi (dãy chỉ số, cặp...) để hiện lại và để lưu thành đáp án hợp lệ.
          sent: payload,
          overridden: false,
          overrideError: '',
          saved: false,
          // «Em đoán thôi»: sếp tự hạ câu đúng thành «Quên».
          guessed: false,
          guessError: '',
          // «Bài này có vấn đề?»: bài đã lưu của thẻ ngữ pháp.
          exerciseId: card.exercise?.exercise_id ?? null,
          reported: false,
          reportError: '',
          reportResult: null,
        };
      }
    } catch (e) {
      if (e.code === 'wrong_form') {
        this.nudge = e.message;
      } else if (e.status === 409 || e.status === 404) {
        // Máy chủ không nhận lượt này (mục đã bị bỏ / đã biết ở thiết bị khác, không còn trong danh
        // sách, hoặc thẻ không còn): gỡ mọi thẻ của mục đó (thẻ kế được bắt đầu lại ngay), rồi tải
        // lại danh sách.
        this.notice = e.message;
        this.removeItem(card.item_id);
        await this.afterRejected();
      } else {
        this.error = e.message;
      }
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /** Sau lượt bị máy chủ từ chối: tải lại hàng đợi, chỉ giữ các thẻ còn lại của buổi này. */
  async afterRejected() {
    await this.load({ only: new Set(this.cards.map((c) => c.card_id)) });
  }

  /** Sang thẻ kế. */
  async advance() {
    this.setCards(this.cards.slice(1));
    await this.refillIfEmpty();
  }

  /**
   * «Tính là đúng» cho câu vừa bị chấm sai oan (máy chủ ghi thêm bản sửa, không xoá lượt gốc, xếp
   * lại lịch như đã trả lời «Được»). `saveAnswer`: lưu câu trả lời thành đáp án hợp lệ của bài (chỉ
   * có ý nghĩa với «điền chỗ trống» và «sắp xếp câu»). Lỗi (đã sửa rồi, thẻ đã trả lời tiếp...) hiện
   * ngay dưới câu và giữ nguyên kết quả cũ.
   */
  async countCorrect(saveAnswer = false) {
    const fb = this.feedback;
    if (!fb || fb.correct || fb.overridden || fb.logId == null || this.busy) return;
    this.busy = true;
    this.changed();
    try {
      const out = await this.api.overrideLog(fb.logId, { save_answer: Boolean(saveAnswer) });
      this.feedback = {
        ...fb,
        correct: true,
        overridden: true,
        saved: Boolean(out?.saved_answer),
        overrideError: '',
      };
    } catch (e) {
      this.feedback = { ...fb, overrideError: e.message };
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /**
   * «Em đoán thôi» cho câu máy chấm đúng (nhanxet 14/12/2026, mục 3.2): máy chủ ghi bản sửa «Quên»
   * (lượt gốc giữ nguyên) và xếp lại lịch, nên thẻ quay lại sớm và không được tính là nhớ.
   */
  async markGuessed() {
    const fb = this.feedback;
    if (!canMarkGuessed(fb) || this.busy) return;
    this.busy = true;
    this.changed();
    try {
      await this.api.guessedLog(fb.logId);
      this.feedback = { ...fb, guessed: true, rating: 'again', guessError: '' };
    } catch (e) {
      this.feedback = { ...fb, guessError: e.message };
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /**
   * «Bài này có vấn đề?» (nhanxet 14/12/2026 vòng sau, mục 5): máy chủ gỡ bài, loại lượt vừa rồi khỏi
   * đánh giá (lượt gốc giữ để truy vết), xếp lại lịch ôn từ các lượt hợp lệ, rút câu sai khỏi hồ sơ
   * lỗi. Thời gian đã học vẫn tính. `reason` không bắt buộc.
   */
  async reportExercise(reason = '') {
    const fb = this.feedback;
    if (!canReportExercise(fb) || this.busy) return;
    this.busy = true;
    this.changed();
    try {
      const out = await this.api.reportLog(fb.logId, { exercise_id: fb.exerciseId, reason: String(reason).trim() });
      this.feedback = { ...fb, reported: true, reportResult: out ?? {}, reportError: '' };
    } catch (e) {
      this.feedback = { ...fb, reportError: e.message };
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /** «Tiếp» sau câu do máy chủ chấm. */
  async next() {
    if (!this.feedback || this.busy) return;
    this.busy = true;
    this.changed();
    try {
      await this.advance();
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  /** «Đã biết» (`known`) hoặc «Bỏ từ này» (`drop`) cho mục của thẻ đang hiện. */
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
