// Thang gợi ý và bước đối chiếu trong lượt ôn (`npm test` trong web/).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ReviewSession, hintStepsOf, hintParams, grammarExtras } from './review-session.js';

const choiceCard = (extra = {}) => ({
  card_id: 7,
  item_id: 70,
  skill: 'usage',
  grammar: { id: 70, pattern: '〜から' },
  exercise: { type: 'choice', exercise_id: 11, hint_steps: 2, data: { type: 'choice', stem: 's', options: ['a', 'b'] } },
  ...extra,
});

function fakeApi({ hints = [], answer = { correct: true, expected: 'a', rating: 'good', log_id: 1 } } = {}) {
  const calls = { hint: [], answer: [] };
  return {
    calls,
    async queue() {
      return { cards: [], next_due: null, probes: [] };
    },
    async hint(cardId, params) {
      calls.hint.push({ cardId, params });
      const h = hints.shift();
      if (h instanceof Error) throw h;
      return h;
    },
    async answer(cardId, body) {
      calls.answer.push({ cardId, body });
      return answer;
    },
  };
}

function session(api, cards) {
  const s = new ReviewSession({ api, now: () => new Date('2026-12-10T02:00:00Z'), perf: () => 1000 });
  s.setCards(cards);
  return s;
}

test('thẻ lật không có thang gợi ý; câu khác có tối đa 2 gợi ý', () => {
  assert.equal(hintStepsOf({ skill: 'meaning' }), 0);
  assert.equal(hintStepsOf({ skill: 'meaning', exercise: { type: 'flip', hint_steps: 2 } }), 0);
  assert.equal(hintStepsOf(choiceCard()), 2);
  assert.equal(hintStepsOf(choiceCard({ exercise: { type: 'choice', hint_steps: 9 } })), 2);
  assert.equal(hintStepsOf(choiceCard({ exercise: { type: 'kana_input' } })), 0);
});

test('hỏi gợi ý theo từng bước, gửi kèm bài hoặc mẫu của bước đối chiếu', async () => {
  const api = fakeApi({ hints: [{ step: 1, text: 'g1', has_more: true }, { step: 2, text: 'g2', eliminate: 'b', has_more: false }] });
  const s = session(api, [choiceCard()]);
  assert.equal(s.hintsRemaining, 2);
  await s.requestHint();
  await s.requestHint();
  assert.deepEqual(api.calls.hint.map((c) => c.params), [
    { step: 1, exercise_id: 11 },
    { step: 2, exercise_id: 11 },
  ]);
  assert.equal(s.hints.shown.length, 2);
  assert.equal(s.hintsRemaining, 0);
  // Hết gợi ý thì không hỏi nữa.
  await s.requestHint();
  assert.equal(api.calls.hint.length, 2);

  const contrast = choiceCard({ contrast_with: { item_id: 71, text: '〜ので' }, exercise: { type: 'choice', hint_steps: 1 } });
  assert.deepEqual(hintParams(contrast, 1), { step: 1, contrast_with: 71 });
  assert.deepEqual(grammarExtras(contrast), { contrast_with: 71 });
});

test('trả lời sau gợi ý gửi hints_used; xem đáp án gửi gave_up và tính là sai', async () => {
  const api = fakeApi({ hints: [{ step: 1, text: 'g1' }] });
  const s = session(api, [choiceCard(), choiceCard({ card_id: 8 })]);
  await s.requestHint();
  await s.choose('a');
  assert.equal(api.calls.answer[0].body.hints_used, 1);
  assert.equal(s.feedback.hintsUsed, 1);
  assert.equal(s.feedback.gaveUp, false);
  await s.next();
  // Thẻ mới bắt đầu lại: chưa có gợi ý nào.
  assert.equal(s.hints.shown.length, 0);
  const api2 = fakeApi({ answer: { correct: false, expected: 'a', rating: 'again', log_id: 2, gave_up: true } });
  const s2 = session(api2, [choiceCard()]);
  await s2.revealAnswer();
  assert.deepEqual(
    { gave: api2.calls.answer[0].body.gave_up, hints: api2.calls.answer[0].body.hints_used, type: api2.calls.answer[0].body.exercise_type },
    { gave: true, hints: 0, type: 'choice' },
  );
  assert.equal(s2.feedback.gaveUp, true);
  assert.equal(s2.feedback.correct, false);
});

test('thẻ lật không gửi hints_used và không xem đáp án được', async () => {
  const api = fakeApi();
  const s = session(api, [{ card_id: 1, item_id: 1, skill: 'meaning', word: { written: 'a' } }]);
  s.flip();
  await s.grade('good');
  assert.equal('hints_used' in api.calls.answer[0].body, false);
  const s2 = session(fakeApi(), [{ card_id: 1, item_id: 1, skill: 'meaning', word: { written: 'a' } }]);
  await s2.revealAnswer();
  assert.equal(s2.feedback, null);
});

test('gợi ý lỗi hiện thông báo, không đổi gợi ý đã mở; đổi thẻ giữa chừng thì bỏ kết quả', async () => {
  const s = session(fakeApi({ hints: [new Error('Hỏng')] }), [choiceCard()]);
  await s.requestHint();
  assert.equal(s.hints.error, 'Hỏng');
  assert.equal(s.hints.shown.length, 0);
  assert.equal(s.hintsRemaining, 2, 'hỏi lại được');

  let release;
  const slow = fakeApi({ hints: [{ step: 1, text: 'cũ' }] });
  slow.hint = () => new Promise((r) => (release = () => r({ step: 1, text: 'cũ' })));
  const s2 = session(slow, [choiceCard(), choiceCard({ card_id: 9 })]);
  const p = s2.requestHint();
  s2.setCards(s2.cards.slice(1));
  release();
  await p;
  assert.equal(s2.hints.shown.length, 0);
});
