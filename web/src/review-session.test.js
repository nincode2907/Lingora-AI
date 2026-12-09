// Kiểm logic lượt ôn (chạy: `npm test` trong web/). Dùng `node:test` có sẵn, không cần gói thêm.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ReviewSession, exerciseType } from './review-session.js';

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

test('tải lần đầu lỗi: không có thẻ, báo tải lỗi (không báo «đã ôn hết»)', async () => {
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

test('sửa nghĩa: câu «chọn nghĩa» sắp tới giữ dạng bài, đáp án đúng cũ được thay bằng nghĩa mới', async () => {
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
