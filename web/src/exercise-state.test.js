// Kiểm trạng thái hai dạng bài tự dựng giao diện: sắp xếp câu và ghép cặp (`npm test` trong web/).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  startOrdering,
  bankOf,
  sentenceOf,
  pick,
  unpick,
  reset,
  isComplete as orderingComplete,
  answerOrder,
  sentenceText,
} from './ordering.js';
import {
  startMatching,
  tapLeft,
  tapRight,
  leftOfRight,
  isComplete as matchingComplete,
  answerPairs,
} from './matching.js';

// Máy chủ gửi các mảnh đã xáo; `index` là vị trí đúng.
const PIECES = [
  { index: 2, text: '食べたい' },
  { index: 0, text: '私は' },
  { index: 3, text: 'です。' },
  { index: 1, text: 'すしを' },
];

test('sắp xếp câu: chọn theo thứ tự, gửi dãy index, kho giữ thứ tự gửi', () => {
  let s = startOrdering(PIECES);
  assert.deepEqual(bankOf(s).map((p) => p.index), [2, 0, 3, 1]);
  assert.equal(orderingComplete(s), false);
  assert.deepEqual(answerOrder(s), [], 'chưa đủ mảnh thì không gửi');

  s = pick(s, 0);
  s = pick(s, 1);
  assert.deepEqual(bankOf(s).map((p) => p.index), [2, 3]);
  assert.equal(sentenceText(s), '私はすしを');
  s = pick(s, 2);
  s = pick(s, 3);
  assert.equal(orderingComplete(s), true);
  assert.deepEqual(answerOrder(s), [0, 1, 2, 3]);
  assert.equal(sentenceText(s), '私はすしを食べたいです。');
});

test('sắp xếp câu: trả mảnh về kho, chọn lặp hay mảnh lạ không đổi gì, xếp lại từ đầu', () => {
  let s = startOrdering(PIECES);
  s = pick(s, 3);
  s = pick(s, 0);
  assert.equal(pick(s, 3), s, 'mảnh đã ở trong câu');
  assert.equal(pick(s, 99), s, 'mảnh không có');
  s = unpick(s, 3);
  assert.deepEqual(sentenceOf(s).map((p) => p.index), [0]);
  assert.deepEqual(bankOf(s).map((p) => p.index), [2, 3, 1], 'mảnh trả về đứng đúng chỗ cũ trong kho');
  assert.equal(unpick(s, 3), s);
  assert.deepEqual(reset(s).chosen, []);
  assert.deepEqual(PIECES.map((p) => p.index), [2, 0, 3, 1], 'không sửa dữ liệu máy chủ gửi');
});

test('sắp xếp câu: không có mảnh nào thì không gửi được', () => {
  const s = startOrdering([]);
  assert.equal(orderingComplete(s), false);
  assert.deepEqual(answerOrder(s), []);
});

const LEFTS = ['〜から', '〜ので', '〜たい'];
const RIGHTS = ['muốn làm', 'vì (chủ quan)', 'vì (khách quan)'];

test('ghép cặp: chọn vế trái rồi vế phải, gửi cặp theo thứ tự vế trái', () => {
  let s = startMatching(LEFTS, RIGHTS);
  s = tapLeft(s, '〜ので');
  assert.equal(s.selected, '〜ので');
  s = tapRight(s, 'vì (khách quan)');
  assert.equal(s.selected, null);
  assert.equal(leftOfRight(s, 'vì (khách quan)'), '〜ので');
  assert.equal(matchingComplete(s), false);
  assert.deepEqual(answerPairs(s), []);

  s = tapRight(tapLeft(s, '〜たい'), 'muốn làm');
  s = tapRight(tapLeft(s, '〜から'), 'vì (chủ quan)');
  assert.equal(matchingComplete(s), true);
  assert.deepEqual(answerPairs(s), [
    ['〜から', 'vì (chủ quan)'],
    ['〜ので', 'vì (khách quan)'],
    ['〜たい', 'muốn làm'],
  ]);
});

test('ghép cặp: gỡ cặp, đổi vế phải, chạm vế phải khi chưa chọn trái', () => {
  let s = startMatching(LEFTS, RIGHTS);
  s = tapRight(tapLeft(s, '〜から'), 'muốn làm');
  // Chạm vế phải đã ghép (chưa chọn vế trái): gỡ cặp.
  s = tapRight(s, 'muốn làm');
  assert.deepEqual(s.pairs, {});
  // Chạm vế phải khi chưa chọn gì và chưa ghép: không làm gì.
  assert.equal(tapRight(s, 'vì (chủ quan)'), s);

  // Vế phải đã ghép cho vế trái khác thì cặp cũ bị gỡ.
  s = tapRight(tapLeft(s, '〜から'), 'vì (chủ quan)');
  s = tapRight(tapLeft(s, '〜ので'), 'vì (chủ quan)');
  assert.deepEqual(s.pairs, { '〜ので': 'vì (chủ quan)' });

  // Chạm lại vế trái đang chọn thì bỏ chọn; chạm vế trái đã ghép thì gỡ cặp và chọn lại.
  s = tapLeft(s, '〜たい');
  s = tapLeft(s, '〜たい');
  assert.equal(s.selected, null);
  s = tapLeft(s, '〜ので');
  assert.deepEqual(s.pairs, {});
  assert.equal(s.selected, '〜ので');
  assert.equal(tapLeft(s, 'không có'), s);
});
