import { test } from 'node:test';
import assert from 'node:assert/strict';
import { guidedKey, guidedReady, ReviewSession } from './review-session.js';
import { guidedLabel } from './lesson-intro.js';

const word = (id) => ({
  card_id: id * 10,
  item_id: id,
  skill: 'meaning',
  mode: 'new',
  word: { written: `語${id}`, reading: `よみ${id}`, meanings: ['word'], meanings_vi: { value: [`nghĩa ${id}`] }, examples: [] },
});
const guided = (step, after, extra = {}) => ({
  plan_id: 7,
  version: 1,
  step,
  item_ids: after,
  after_intro_of: after,
  form: 'cloze',
  targets_weakness: false,
  help: { title: 'Hai việc', text: 'Điểm giảng.', anchor_ja: '語1と語2です。', anchor_vi: 'Là hai thứ.' },
  data: { id: 0, type: 'cloze', stem: '＿＿と語2です。', hint_vi: 'Dựa vào câu ví dụ.' },
  ...extra,
});

test('bài có hướng dẫn chỉ sẵn sàng khi mọi mục cần giới thiệu đã giới thiệu, mỗi bài một lần', () => {
  const all = [guided(0, [1, 2]), guided(1, [3]), guided(2, [])];
  assert.deepEqual(guidedReady(all, new Set([1]), new Set()).map((g) => g.step), [2]);
  assert.deepEqual(guidedReady(all, new Set([1, 2]), new Set()).map((g) => g.step), [0, 2]);
  assert.deepEqual(guidedReady(all, new Set([1, 2]), new Set([guidedKey(all[0])])).map((g) => g.step), [2]);
  assert.equal(guidedLabel(all[0]), 'Luyện có hướng dẫn');
  assert.equal(guidedLabel({ targets_weakness: true }), 'Luyện có hướng dẫn · chữa điểm yếu');
});

test('hết lô giới thiệu: luyện có hướng dẫn trước, rồi mới tính giờ câu hỏi của thẻ', async () => {
  let t = 0;
  const sent = [];
  const api = {
    queue: async () => ({ cards: [word(1), word(2)], next_due: null, guided: [guided(0, [1, 2])] }),
    intro: async () => {},
    guidedAnswer: async (body) => {
      sent.push(body);
      return { correct: false, expected: '語1', given: 'x', feedback_vi: '語1と語2です。 · Là hai thứ.' };
    },
  };
  const s = new ReviewSession({ api, perf: () => t });
  await s.load();
  assert.equal(s.guidedView, null, 'chưa giới thiệu xong thì chưa luyện');
  s.introNext();
  t = 1000;
  s.introNext();
  assert.equal(s.intro, null);
  assert.equal(s.guidedView.ex.step, 0);
  assert.equal(s.guidedView.total, 1);
  t = 7000;
  await s.guidedAnswer({ typed: 'x' });
  assert.deepEqual(sent, [{ plan_id: 7, step: 0, response_ms: 6000, typed: 'x' }]);
  assert.equal(s.guidedView.feedback.correct, false);
  assert.equal(s.reviewed, 0, 'không phải lượt ôn');
  assert.equal(s.countedMs, 1000 + 6000, 'thời gian luyện là thời gian học');
  await s.guidedAnswer({ typed: 'y' });
  assert.equal(sent.length, 1, 'đã có kết quả thì không gửi lại');
  t = 9000;
  s.guidedNext();
  assert.equal(s.guidedView, null);
  assert.equal(s.shownPerf, 9000, 'giờ trả lời của thẻ tính từ lúc vào câu hỏi');
  assert.equal(s.current.item_id, 1);
});

test('kiểm tra luôn: bỏ cả giới thiệu lẫn luyện có hướng dẫn của các mục đó', async () => {
  const api = {
    queue: async () => ({ cards: [word(1), word(2)], next_due: null, guided: [guided(0, [1, 2])] }),
    intro: async () => {},
  };
  const s = new ReviewSession({ api, perf: () => 0 });
  await s.load();
  s.introSkipAll();
  assert.equal(s.guidedView, null);
  assert.equal(s.current.item_id, 1);
  // Lần tải sau gửi lại cùng bài: không đưa ra nữa trong lượt.
  s.takeGuided([guided(0, [1, 2])]);
  assert.equal(s.prepareGuided(), false);
});

test('bỏ luyện giữa chừng: vào câu hỏi ngay; lỗi mạng vẫn cho đi tiếp', async () => {
  const api = {
    queue: async () => ({ cards: [word(1), word(2)], next_due: null, guided: [guided(0, [1]), guided(1, [2])] }),
    intro: async () => {},
    guidedAnswer: async () => {
      throw new Error('Mất kết nối');
    },
  };
  const s = new ReviewSession({ api, perf: () => 0 });
  await s.load();
  s.introNext();
  s.introNext();
  assert.equal(s.guidedView.total, 2);
  await s.guidedAnswer({ typed: 'x' });
  assert.equal(s.guidedView.error, 'Mất kết nối');
  s.guidedNext();
  assert.equal(s.guidedView.index, 1);
  assert.equal(s.guidedView.error, '');
  s.guidedSkip();
  assert.equal(s.guidedView, null);
  assert.equal(s.current.item_id, 1);
});
