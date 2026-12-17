// Kiểm logic lượt ôn (chạy: `npm test` trong web/). Dùng `node:test` có sẵn, không cần gói thêm.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ReviewSession, exerciseType, canMarkGuessed } from './review-session.js';

function card(cardId, itemId, skill = 'meaning') {
  return { card_id: cardId, item_id: itemId, skill, word: { written: `w${itemId}`, reading: `r${itemId}` } };
}

function httpError(status, message) {
  const e = new Error(message);
  e.status = status;
  return e;
}

/** Đồng hồ giả: `tick(ms)` cho cả giờ (`now`) lẫn đồng hồ đơn điệu (`perf`) tiến lên. */
function clock() {
  let ms = Date.parse('2026-12-08T02:00:00.000Z');
  let perf = 1000;
  return {
    now: () => new Date(ms),
    perf: () => perf,
    tick(d) {
      ms += d;
      perf += d;
    },
  };
}

/** API giả: hàng đợi trả lần lượt theo `queues` (Error thì ném), câu trả lời theo `answers`. */
function fakeApi({ queues, answers = [] }) {
  const calls = { answer: [], drop: [], known: [] };
  return {
    calls,
    async queue() {
      const next = queues.shift();
      if (next instanceof Error) throw next;
      return next;
    },
    async answer(cardId, body) {
      calls.answer.push({ cardId, body });
      const next = answers.shift();
      if (next instanceof Error) throw next;
      return next ?? {};
    },
    async drop(itemId) {
      calls.drop.push(itemId);
      return {};
    },
    async known(itemId) {
      calls.known.push(itemId);
      return {};
    },
  };
}

test('bị từ chối (409) rồi tải lại lỗi: thẻ kế chưa lật và có mốc giờ mới', async () => {
  const c = clock();
  const api = fakeApi({
    queues: [
      { cards: [card(1, 10), card(2, 10, 'reading'), card(3, 20)], next_due: null },
      new Error('Không kết nối được máy chủ.'),
    ],
    answers: [httpError(409, 'Từ này đã bị bỏ (có thể ở thiết bị khác); lượt này không được lưu.')],
  });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  const firstShownAt = s.shownAt;

  c.tick(5000);
  s.flip();
  assert.equal(s.flipped, true);
  await s.grade('good');

  // Mọi thẻ của mục 10 bị gỡ; thẻ còn lại (mục 20) hiện ra chưa lật, mốc giờ là lúc đổi thẻ.
  assert.deepEqual(s.cards.map((x) => x.card_id), [3]);
  assert.equal(s.current.card_id, 3);
  assert.equal(s.flipped, false);
  assert.notEqual(s.shownAt, firstShownAt);
  assert.equal(s.shownAt, c.now().toISOString());
  assert.equal(s.loadFailed, true);
  assert.match(s.error, /Không kết nối/);
  assert.match(s.notice, /đã bị bỏ/);
  assert.equal(s.busy, false);

  // Thẻ kế phải lật lại mới chấm được, và thời gian trả lời tính từ lúc thẻ này hiện.
  await s.grade('good');
  assert.equal(api.calls.answer.length, 1, 'chưa lật thì không gửi');
  c.tick(2000);
  s.flip();
  await s.grade('good').catch(() => {});
  const sent = api.calls.answer[1];
  assert.equal(sent.cardId, 3);
  assert.equal(sent.body.response_ms, 2000);
  assert.equal(sent.body.shown_at, '2026-12-08T02:00:05.000Z');
});

test('trả lời xong: thẻ kế chưa lật, thời gian trả lời đo riêng từng thẻ', async () => {
  const c = clock();
  const api = fakeApi({ queues: [{ cards: [card(1, 10), card(2, 20)], next_due: null }] });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  c.tick(3000);
  s.flip();
  await s.grade('good');
  assert.equal(api.calls.answer[0].body.response_ms, 3000);
  assert.equal(s.current.card_id, 2);
  assert.equal(s.flipped, false);
  assert.equal(s.reviewed, 1);
  c.tick(1500);
  s.flip();
  await s.grade('again');
  assert.equal(api.calls.answer[1].body.response_ms, 1500);
});

test('lỗi mạng khi trả lời: giữ thẻ đang lật để bấm lại', async () => {
  const c = clock();
  const api = fakeApi({
    queues: [{ cards: [card(1, 10), card(2, 20)], next_due: null }],
    answers: [new Error('Không kết nối được máy chủ.')],
  });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  s.flip();
  await s.grade('good');
  assert.equal(s.current.card_id, 1);
  assert.equal(s.flipped, true);
  assert.match(s.error, /Không kết nối/);
});

test('bỏ từ: gỡ mọi thẻ của từ, thẻ kế chưa lật', async () => {
  const c = clock();
  const api = fakeApi({
    queues: [{ cards: [card(1, 10), card(2, 10, 'reading'), card(3, 20)], next_due: null }],
  });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  s.flip();
  c.tick(4000);
  await s.setItem('drop');
  assert.deepEqual(api.calls.drop, [10]);
  assert.deepEqual(s.cards.map((x) => x.card_id), [3]);
  assert.equal(s.flipped, false);
  assert.equal(s.shownAt, c.now().toISOString());
});

test('tải lần đầu lỗi: không có thẻ, báo tải lỗi (không báo “đã ôn hết”)', async () => {
  const c = clock();
  const api = fakeApi({ queues: [new Error('Không kết nối được máy chủ.')] });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  assert.equal(s.current, null);
  assert.equal(s.loadFailed, true);
  assert.equal(s.loading, false);
});

test('sửa nghĩa ngay trên thẻ: mọi thẻ của từ hiện nghĩa mới, thẻ đang lật giữ nguyên', async () => {
  const c = clock();
  const api = fakeApi({
    queues: [{ cards: [card(1, 10), card(2, 20), card(3, 10, 'reading')], next_due: null }],
  });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  s.flip();
  const shownAt = s.shownAt;
  c.tick(3000);

  s.updateMeaning(10, ['hôm nay']);

  assert.equal(s.flipped, true);
  assert.equal(s.shownAt, shownAt);
  assert.deepEqual(s.cards[0].word.meanings_vi, { value: ['hôm nay'], origin: 'manual' });
  assert.deepEqual(s.cards[2].word.meanings_vi, { value: ['hôm nay'], origin: 'manual' });
  assert.equal(s.cards[1].word.meanings_vi, undefined);
});

test('sửa nghĩa: câu “chọn nghĩa” sắp tới giữ dạng bài, đáp án đúng cũ được thay bằng nghĩa mới', async () => {
  const c = clock();
  const choice = (id, item) => ({
    ...card(id, item),
    word: { ...card(id, item).word, meanings_vi: { value: ['a'], origin: 'ai' } },
    exercise: { type: 'choice', options: ['b', 'a', 'c', 'd'] },
  });
  const api = fakeApi({ queues: [{ cards: [choice(1, 10), choice(2, 10), choice(3, 20)], next_due: null }] });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();

  s.updateMeaning(10, ['hôm nay']);

  assert.deepEqual(s.cards[0].exercise.options, ['b', 'a', 'c', 'd'], 'câu đang hiện giữ nguyên');
  assert.equal(exerciseType(s.cards[1]), 'choice');
  assert.deepEqual(s.cards[1].exercise.options, ['b', 'hôm nay', 'c', 'd']);
  assert.deepEqual(s.cards[2].exercise.options, ['b', 'a', 'c', 'd'], 'từ khác không đổi');

  s.updateMeaning(20, ['b']);
  assert.equal(exerciseType(s.cards[2]), 'flip', 'nghĩa mới trùng phương án nhiễu thì chuyển thẻ lật');

  s.updateMeaning(10, ['hôm nay', 'c']);
  assert.equal(exerciseType(s.cards[1]), 'flip', 'nghĩa phụ trùng phương án nhiễu cũng chuyển thẻ lật');
});

// ---- Thẻ ngữ pháp: bài tập dựng sẵn, chấm ngay, «tính là đúng» ----

function grammarCard(cardId, itemId, type, extra = {}) {
  return {
    card_id: cardId,
    item_id: itemId,
    skill: 'usage',
    grammar: { id: itemId, pattern: '〜から' },
    exercise: { type, exercise_id: 70 + cardId, data: { id: 70 + cardId, type, hint_vi: 'Gợi ý' }, ...extra },
  };
}

test('thẻ ngữ pháp: mỗi dạng gửi đúng trường kèm exercise_id và recheck_id', async () => {
  const api = fakeApi({
    queues: [
      {
        cards: [
          grammarCard(1, 10, 'choice'),
          grammarCard(2, 10, 'cloze'),
          grammarCard(3, 11, 'ordering', { recheck_id: 5 }),
          grammarCard(4, 12, 'matching'),
        ],
        next_due: null,
      },
    ],
    answers: [
      { correct: true, expected: 'から', log_id: 1 },
      { correct: true, expected: '本 / 雑誌', log_id: 2 },
      { correct: true, expected: '私はすしを食べたいです。', log_id: 3 },
      { correct: true, expected: '〜から → vì', log_id: 4 },
    ],
  });
  const s = new ReviewSession({ api });
  await s.load();

  // Gọi sai dạng thì không gửi gì.
  await s.fill('x');
  await s.arrange([0, 1]);
  await s.match([['a', 'b']]);
  assert.equal(api.calls.answer.length, 0);

  await s.choose('から');
  await s.next();
  await s.fill('  ざっし ');
  await s.next();
  await s.arrange([0, 1, 2, 3]);
  await s.next();
  await s.match([['〜から', 'vì']]);

  const [a, b, c, d] = api.calls.answer;
  assert.equal(a.body.exercise_type, 'choice');
  assert.equal(a.body.choice, 'から');
  assert.equal(a.body.exercise_id, 71);
  assert.equal('recheck_id' in a.body, false);
  assert.equal(b.body.exercise_type, 'cloze');
  assert.equal(b.body.typed, 'ざっし', 'bỏ khoảng trắng hai đầu');
  assert.equal(b.body.exercise_id, 72);
  assert.equal(c.body.exercise_type, 'ordering');
  assert.deepEqual(c.body.order, [0, 1, 2, 3]);
  assert.equal(c.body.recheck_id, 5);
  assert.equal(d.body.exercise_type, 'matching');
  assert.deepEqual(d.body.pairs, [['〜から', 'vì']]);
  assert.equal(s.feedback.correct, true);
});

test('thẻ ngữ pháp: cloze rỗng và sắp xếp rỗng không gửi', async () => {
  const api = fakeApi({ queues: [{ cards: [grammarCard(1, 10, 'cloze')], next_due: null }] });
  const s = new ReviewSession({ api });
  await s.load();
  await s.fill('   ');
  assert.equal(api.calls.answer.length, 0);
});

test('“tính là đúng”: sửa câu bị chấm sai, giữ kết quả cũ khi máy chủ từ chối', async () => {
  const api = fakeApi({
    queues: [{ cards: [grammarCard(1, 10, 'cloze')], next_due: null }],
    answers: [{ correct: false, expected: '本 / 雑誌', log_id: 9, mistake_id: 4 }],
  });
  const overrides = [];
  const replies = [httpError(409, 'Thẻ này đã được trả lời tiếp.'), { saved_answer: true, rating: 'good' }];
  api.overrideLog = async (logId, body) => {
    overrides.push({ logId, body });
    const r = replies.shift();
    if (r instanceof Error) throw r;
    return r;
  };
  const s = new ReviewSession({ api });
  await s.load();
  await s.fill('冊子');
  assert.equal(s.feedback.correct, false);
  assert.equal(s.feedback.logId, 9);
  assert.equal(s.feedback.mistakeId, 4);

  // Lần đầu bị từ chối: vẫn là câu sai, có báo lỗi.
  await s.countCorrect(true);
  assert.equal(s.feedback.correct, false);
  assert.equal(s.feedback.overridden, false);
  assert.match(s.feedback.overrideError, /trả lời tiếp/);

  await s.countCorrect(true);
  assert.deepEqual(overrides, [
    { logId: 9, body: { save_answer: true } },
    { logId: 9, body: { save_answer: true } },
  ]);
  assert.equal(s.feedback.correct, true);
  assert.equal(s.feedback.overridden, true);
  assert.equal(s.feedback.saved, true);
  assert.equal(s.feedback.overrideError, '');

  // Đã sửa rồi thì không gọi lại.
  await s.countCorrect(false);
  assert.equal(overrides.length, 2);
});

test('“tính là đúng” không áp dụng cho câu đúng', async () => {
  const api = fakeApi({
    queues: [{ cards: [grammarCard(1, 10, 'choice')], next_due: null }],
    answers: [{ correct: true, expected: 'から', log_id: 3 }],
  });
  let called = 0;
  api.overrideLog = async () => {
    called += 1;
    return {};
  };
  const s = new ReviewSession({ api });
  await s.load();
  await s.choose('から');
  await s.countCorrect(false);
  assert.equal(called, 0);
});

test('tổng kết lượt ôn: số phút tính từ thời gian trả lời, mỗi câu tối đa 60 giây', async () => {
  const c = clock();
  const api = fakeApi({ queues: [{ cards: [card(1, 10), card(2, 20)], next_due: null }, { cards: [], next_due: null }] });
  const s = new ReviewSession({ api, now: c.now, perf: c.perf });
  await s.load();
  assert.equal(s.minutesStudied, 0);
  c.tick(3000);
  s.flip();
  await s.grade('good');
  c.tick(10 * 60000);
  s.flip();
  await s.grade('good');
  assert.equal(s.countedMs, 63000);
  assert.equal(s.minutesStudied, 2);
  assert.equal(s.current, null);
});

test('câu dò: tải thêm lô thẻ trong cùng lượt không chèn quá hai câu; lượt mới lại có câu dò', async () => {
  const probe = (id) => ({ id, question: { item_id: 100 + id } });
  const api = fakeApi({
    queues: [
      { cards: [card(1, 10)], next_due: null, probes: [probe(1), probe(2)] },
      // Hai câu đầu đã trả lời: máy chủ cấp hai câu mới cho lần tải này.
      { cards: [card(2, 20)], next_due: null, probes: [probe(3), probe(4)] },
      { cards: [card(2, 20)], next_due: null, probes: [probe(3), probe(4)] },
      { cards: [], next_due: null, probes: [] },
      // Lượt ôn mới.
      { cards: [card(3, 30)], next_due: null, probes: [probe(3), probe(4)] },
    ],
  });
  const s = new ReviewSession({ api });
  await s.load();
  assert.deepEqual(s.probes.map((p) => p.id), [1, 2]);
  s.flip();
  await s.grade('good');
  assert.equal(s.current, null, 'hết số thẻ của buổi thì dừng');
  assert.equal(s.extra, 1);
  await s.load();
  assert.equal(s.current.card_id, 2);
  assert.deepEqual(s.probes.map((p) => p.id), [1, 2], 'lô thẻ thứ hai không thêm câu dò');
  s.flip();
  await s.grade('good');
  assert.equal(s.current, null);
  assert.deepEqual(s.probes.map((p) => p.id), [1, 2]);

  const fresh = new ReviewSession({ api });
  await fresh.load();
  assert.deepEqual(fresh.probes.map((p) => p.id), [3, 4]);
});

test('câu dò: câu chưa trả lời được cấp lại khi tải lô sau thì không tính thành câu mới', async () => {
  const probe = (id) => ({ id, question: { item_id: 100 + id } });
  const api = fakeApi({
    queues: [
      { cards: [card(1, 10)], next_due: null, probes: [probe(1)] },
      { cards: [card(2, 20)], next_due: null, probes: [probe(1), probe(5)] },
      { cards: [card(2, 20)], next_due: null, probes: [probe(1), probe(5)] },
    ],
  });
  const s = new ReviewSession({ api });
  await s.load();
  s.flip();
  await s.grade('good');
  await s.load();
  assert.deepEqual(s.probes.map((p) => p.id), [1, 5]);
});

test('buổi ôn dừng đúng số thẻ ban đầu; thẻ tới lượt thêm chỉ được báo, bấm mới học tiếp', async () => {
  const api = fakeApi({
    queues: [
      { cards: [card(1, 10), card(2, 20)], next_due: null },
      { cards: [card(7, 70), card(8, 80), card(1, 10)], next_due: null },
      { cards: [card(7, 70), card(8, 80), card(1, 10)], next_due: null },
    ],
  });
  const s = new ReviewSession({ api });
  await s.load();
  assert.equal(s.planned, 2);
  for (let i = 0; i < 2; i += 1) {
    s.flip();
    await s.grade('good');
  }
  assert.equal(s.current, null);
  assert.equal(s.extra, 3);
  assert.match(s.extraNote, /thêm 3 thẻ tới lượt/);
  await s.load();
  assert.equal(s.cards.length, 3);
  assert.equal(s.extra, 0);
  assert.equal(s.extraNote, '');
});

test('lượt bị từ chối: tải lại chỉ giữ thẻ của buổi, không kéo thẻ khác vào', async () => {
  const api = fakeApi({
    queues: [
      { cards: [card(1, 10), card(2, 20)], next_due: null },
      { cards: [card(9, 90), card(2, 20)], next_due: null },
    ],
    answers: [httpError(409, 'Từ này đã bị bỏ.')],
  });
  const s = new ReviewSession({ api });
  await s.load();
  s.flip();
  await s.grade('good');
  assert.deepEqual(s.cards.map((c) => c.card_id), [2]);
});

test('điền từ đúng từ mà sai dạng: nhắc gõ lại, không ghi lượt, không đổi thẻ', async () => {
  const wrongForm = httpError(422, 'Đúng từ rồi. Câu này cần dạng khác của từ.');
  wrongForm.code = 'wrong_form';
  const api = fakeApi({
    queues: [{ cards: [{ ...card(1, 10, 'recall'), exercise: { type: 'cloze' } }], next_due: null }],
    answers: [wrongForm, { correct: true, expected: '会い (あい), từ 会う', log_id: 5 }],
  });
  const s = new ReviewSession({ api });
  await s.load();
  await s.fill('あう');
  assert.match(s.nudge, /dạng khác/);
  assert.equal(s.feedback, null);
  assert.equal(s.error, '');
  assert.equal(s.reviewed, 0);
  assert.equal(s.current.card_id, 1);
  await s.fill('あい');
  assert.equal(s.nudge, '');
  assert.equal(s.feedback.correct, true);
  assert.equal(s.reviewed, 1);
});

test('kết quả câu chọn giữ danh sách đáp án đúng của máy chủ (nghĩa có thể chứa "; ")', async () => {
  const api = fakeApi({
    queues: [{ cards: [grammarCard(1, 10, 'choice')], next_due: null }],
    answers: [{ correct: false, expected: 'mắc lỗi; làm sai; nhầm lẫn', expected_list: ['mắc lỗi; làm sai', 'nhầm lẫn'], log_id: 3 }],
  });
  const s = new ReviewSession({ api });
  await s.load();
  await s.choose('から');
  assert.deepEqual(s.feedback.expectedList, ['mắc lỗi; làm sai', 'nhầm lẫn']);
});

test('máy chủ không gửi danh sách đáp án thì expectedList là null', async () => {
  const api = fakeApi({
    queues: [{ cards: [grammarCard(1, 10, 'choice')], next_due: null }],
    answers: [{ correct: false, expected: 'ので', log_id: 3 }],
  });
  const s = new ReviewSession({ api });
  await s.load();
  await s.choose('から');
  assert.equal(s.feedback.expectedList, null);
});

test('«Em đoán thôi» chỉ cho câu máy chấm đúng, còn được tính là nhớ', () => {
  const fb = { correct: true, gaveUp: false, logId: 7, exerciseType: 'choice', rating: 'good' };
  assert.equal(canMarkGuessed(fb), true);
  assert.equal(canMarkGuessed({ ...fb, rating: 'hard' }), true);
  assert.equal(canMarkGuessed({ ...fb, correct: false }), false);
  assert.equal(canMarkGuessed({ ...fb, rating: 'again' }), false, 'gợi ý lộ đáp án: đã là «Quên»');
  assert.equal(canMarkGuessed({ ...fb, guessed: true }), false);
  assert.equal(canMarkGuessed({ ...fb, exerciseType: 'flip' }), false);
  assert.equal(canMarkGuessed({ ...fb, logId: null }), false);
  assert.equal(canMarkGuessed(null), false);
});
