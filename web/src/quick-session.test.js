// Kiểm logic buổi 5 phút (chạy: `npm test`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { QuickSession, OUTCOME_DONE, OUTCOME_MORE, markEarly, moreLabel, quickMinutesLabel, quickProgress, quickTimeLeft } from './quick-session.js';

function card(cardId, itemId, type = 'flip') {
  return { card_id: cardId, item_id: itemId, skill: 'meaning', exercise: { type }, word: { written: `w${itemId}` } };
}

function httpError(status, message) {
  const e = new Error(message);
  e.status = status;
  return e;
}

function fakeApi({ starts, answers = [] }) {
  const calls = { start: 0, answer: [], summary: [], finish: [], queue: 0 };
  return {
    calls,
    async queue() {
      calls.queue += 1;
      return { cards: [], next_due: null };
    },
    async quickStart() {
      calls.start += 1;
      const next = starts.shift();
      if (next instanceof Error) throw next;
      return next;
    },
    async answer(cardId, body) {
      calls.answer.push({ cardId, body });
      const next = answers.shift();
      if (next instanceof Error) throw next;
      return next ?? {};
    },
    async quickSummary(id) {
      calls.summary.push(id);
      return { session_id: id, cards_reviewed: calls.answer.length, new_items: 1, minutes: 1 };
    },
    async quickFinish(id, outcome) {
      calls.finish.push({ id, outcome });
      return { session_id: id, outcome };
    },
  };
}

test('mọi lượt gửi kèm session_id; hết gói thì có tổng kết, không tải hàng đợi ôn', async () => {
  const api = fakeApi({ starts: [{ session_id: 7, target: 25, cards: [card(1, 10), card(2, 20, 'choice')] }] });
  const s = new QuickSession({ api });
  await s.load();
  assert.equal(s.total, 2);
  s.flip();
  await s.grade('good');
  assert.equal(api.calls.answer[0].body.session_id, 7);
  assert.equal(api.calls.answer[0].body.exercise_type, 'flip');

  api.answer = async (cardId, body) => {
    api.calls.answer.push({ cardId, body });
    return { correct: false, expected: 'học sinh' };
  };
  await s.choose('giáo viên');
  // Kết quả có thêm id lượt trả lời và dòng «câu sai» (null khi máy chủ không trả) để «tính là đúng».
  assert.deepEqual(s.feedback, {
    correct: false,
    expected: 'học sinh',
    // Máy chủ giả không gửi expected_list.
    expectedList: null,
    given: 'giáo viên',
    hintsUsed: 0,
    gaveUp: false,
    rating: null,
    hintVi: '',
    contrastNote: '',
    feedbackVi: '',
    errorReasonVi: '',
    offTarget: false,
    hintRevealed: false,
    logId: null,
    mistakeId: null,
    exerciseType: 'choice',
    sent: { choice: 'giáo viên' },
    overridden: false,
    overrideError: '',
    saved: false,
    guessed: false,
    guessError: '',
    exerciseId: null,
    reported: false,
    reportError: '',
    reportResult: null,
  });
  assert.equal(s.done, false, 'chờ bấm “Tiếp”');
  await s.next();
  assert.equal(s.done, true);
  assert.equal(s.summary.cards_reviewed, 2);
  assert.equal(api.calls.queue, 0);
  assert.equal(api.calls.start, 1);
});

test('“học thêm 5 phút” lưu lựa chọn rồi mở buổi mới; “xong hôm nay” chỉ lưu', async () => {
  const api = fakeApi({
    starts: [
      { session_id: 1, target: 8, cards: [card(1, 10)] },
      { session_id: 2, target: 8, cards: [card(3, 30)] },
    ],
  });
  const s = new QuickSession({ api });
  await s.load();
  s.flip();
  await s.grade('easy');
  assert.equal(s.done, true);
  assert.equal(await s.finish(OUTCOME_MORE), true);
  assert.deepEqual(api.calls.finish, [{ id: 1, outcome: 'more' }]);
  assert.equal(s.sessionId, 2);
  assert.equal(s.current.card_id, 3);
  assert.equal(s.reviewed, 0);
  s.flip();
  await s.grade('good');
  assert.equal(await s.finish(OUTCOME_DONE), true);
  assert.deepEqual(api.calls.finish[1], { id: 2, outcome: 'done' });
  assert.equal(api.calls.start, 2);
});

test('gói rỗng: có tổng kết ngay; mở buổi lỗi thì thử lại được', async () => {
  const api = fakeApi({
    starts: [new Error('Không kết nối được máy chủ.'), { session_id: 4, target: 8, cards: [] }],
  });
  const s = new QuickSession({ api });
  await s.load();
  assert.equal(s.loadFailed, true);
  assert.equal(s.done, false);
  await s.load();
  assert.equal(s.done, true);
  assert.equal(s.summary.session_id, 4);
});

test('thẻ bị từ chối (409) giữa buổi: gỡ thẻ của mục đó, không mở buổi mới', async () => {
  const api = fakeApi({
    starts: [{ session_id: 9, target: 8, cards: [card(1, 10), card(2, 10), card(3, 20)] }],
    answers: [httpError(409, 'Mục này đã bị bỏ.')],
  });
  const s = new QuickSession({ api });
  await s.load();
  s.flip();
  await s.grade('good');
  assert.deepEqual(s.cards.map((c) => c.card_id), [3]);
  assert.match(s.notice, /đã bị bỏ/);
  assert.equal(api.calls.start, 1);
});

test('gõ kana: rỗng thì không gửi; có kết quả thì không gửi lại', async () => {
  const api = fakeApi({ starts: [{ session_id: 5, target: 8, cards: [card(1, 10, 'kana_input')] }] });
  api.answer = async (cardId, body) => {
    api.calls.answer.push({ cardId, body });
    return { correct: true, expected: 'がくせい' };
  };
  const s = new QuickSession({ api });
  await s.load();
  await s.type('   ');
  assert.equal(api.calls.answer.length, 0);
  s.flip();
  assert.equal(s.flipped, false, 'thẻ gõ kana không lật');
  await s.type('ガクセイ');
  assert.equal(api.calls.answer[0].body.typed, 'ガクセイ');
  assert.equal(api.calls.answer[0].body.exercise_type, 'kana_input');
  await s.type('がくせい');
  assert.equal(api.calls.answer.length, 1);
  assert.equal(s.feedback.correct, true);
});

test('gói có câu dò: giữ lại để màn hình hỏi; mở buổi mới thì lấy câu dò mới', async () => {
  const probe = { id: 3, question: { item_id: 10, options: ['a', 'b'] } };
  const api = fakeApi({
    starts: [
      { session_id: 1, target: 8, cards: [card(1, 10)], probe },
      { session_id: 2, target: 8, cards: [card(3, 30)] },
    ],
  });
  api.probeAnswer = async (id, body) => {
    api.calls.probe = { id, body };
    return { correct: false, expected: 'a', reopened: true };
  };
  const s = new QuickSession({ api });
  await s.load();
  assert.equal(s.probeSession.pending, true);
  await s.probeSession.answer('b');
  assert.equal(api.calls.probe.id, 3);
  assert.equal(api.calls.probe.body.session_id, 1);
  s.flip();
  await s.grade('good');
  assert.equal(await s.finish(OUTCOME_MORE), true);
  assert.equal(s.probeSession.pending, false, 'buổi mới không có câu dò');
});

test('nhãn số phút: gói đủ cỡ là 5 phút, gói ngắn ghi số phút ước thật', () => {
  assert.equal(quickMinutesLabel(25, 25, 12000), '5 phút');
  assert.equal(quickMinutesLabel(30, 25, 12000), '5 phút');
  // 3 câu × 40 giây = 2 phút (ảnh của ticket #54: thanh 2/3 mà ghi 5 phút).
  assert.equal(quickMinutesLabel(3, 8, 40000), '~2 phút');
  // Rất ngắn vẫn ghi tối thiểu 1 phút; không bao giờ vượt 5 phút.
  assert.equal(quickMinutesLabel(1, 25, 5000), '~1 phút');
  assert.equal(quickMinutesLabel(7, 8, 60000), '~5 phút');
  // Thiếu dữ liệu (máy chủ cũ, gói rỗng): giữ nhãn cũ.
  assert.equal(quickMinutesLabel(3, 25, 0), '5 phút');
  assert.equal(quickMinutesLabel(0, 25, 12000), '5 phút');
});

test('thẻ ôn sớm được gắn cờ early, thẻ khác giữ nguyên', () => {
  const cards = markEarly([card(1, 10), card(2, 20)], [2]);
  assert.equal(cards[0].early, undefined);
  assert.equal(cards[1].early, true);
  assert.deepEqual(markEarly([card(1, 10)], undefined), [card(1, 10)]);
});

test('nhãn mục đích của câu lấp chỗ trống: củng cố, vận dụng, ôn sớm; cặp phân biệt không gắn nhãn', () => {
  const cards = markEarly([card(1, 10), card(2, 20), card(3, 30), card(4, 40), card(5, 50)], [4], {
    1: 'weak',
    2: 'contrast',
    3: 'apply',
    4: 'early',
  });
  assert.equal(cards[0].fill.label, 'Củng cố');
  assert.equal(cards[0].early, undefined);
  assert.equal(cards[1].fill, undefined);
  assert.equal(cards[1].fill_kind, 'contrast');
  assert.equal(cards[2].fill.label, 'Vận dụng');
  assert.equal(cards[3].fill.label, 'Ôn sớm');
  assert.equal(cards[3].early, true);
  assert.deepEqual(cards[4], card(5, 50));
});

test('buổi học giữ thời gian mỗi câu, lý do gói ngắn và cờ ôn sớm của máy chủ', async () => {
  const api = fakeApi({
    starts: [{ session_id: 3, target: 25, ms_per_card: 12000, short_reason: 'Lúc này chỉ còn 2 câu', early: [2], cards: [card(1, 10), card(2, 20)] }],
  });
  const s = new QuickSession({ api });
  await s.load();
  assert.equal(s.msPerCard, 12000);
  assert.equal(s.shortReason, 'Lúc này chỉ còn 2 câu');
  assert.equal(s.cards[1].early, true);
  assert.equal(s.cards[0].early, undefined);
});

test('nút thêm 5 phút nói «củng cố» khi buổi tới chỉ còn thẻ củng cố', () => {
  assert.equal(moreLabel({ kind: 'fill' }), 'Củng cố thêm 5 phút');
  assert.equal(moreLabel({ kind: 'review' }), 'Học thêm 5 phút');
  assert.equal(moreLabel({ kind: 'new' }), 'Học thêm 5 phút');
  assert.equal(moreLabel(undefined), 'Học thêm 5 phút');
});

test('buổi 5 phút nói thời gian còn lại, không đếm thẻ', () => {
  assert.equal(quickTimeLeft(30, 0, 10000), 'còn ~5 phút');
  assert.equal(quickTimeLeft(6, 60000, 20000), 'còn ~2 phút');
  assert.equal(quickTimeLeft(10, 280000, 10000), 'sắp xong');
  assert.equal(quickTimeLeft(0, 0, 10000), '');
  assert.equal(quickProgress(3, 30, 150000), 50);
  assert.equal(quickProgress(30, 30, 1000), 100);
});

test('buổi 5 phút: đủ 5 phút thì dừng, nhưng hỏi nốt mục vừa giới thiệu', async () => {
  const fresh = { ...card(4, 40), mode: 'new' };
  const api = fakeApi({ starts: [{ session_id: 1, target: 30, cards: [card(1, 10), card(2, 20), card(3, 30), fresh] }] });
  let perf = 0;
  const s = new QuickSession({ api, perf: () => perf });
  await s.load();
  s.introSeen.add(40);
  s.countedMs = 4.5 * 60000;
  perf += 40000;
  s.flip();
  await s.grade('good');
  assert.deepEqual(s.cards.map((c) => c.card_id), [4]);
  assert.equal(s.total, 2);
  s.flip();
  await s.grade('good');
  assert.equal(s.done, true);
  assert.deepEqual(api.calls.summary, [1]);
});
