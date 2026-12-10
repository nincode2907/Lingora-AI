import { test } from 'node:test';
import assert from 'node:assert/strict';
import { barRatios, countdownText, daysUntil, fullDay, ratio, shortDay, stageRatio } from './dash-view.js';

test('rút gọn ngày', () => {
  assert.equal(shortDay('2026-12-09'), '09/12');
  assert.equal(shortDay('lạ'), 'lạ');
  assert.equal(fullDay('2027-07-05'), '05/07/2027');
  assert.equal(fullDay(null), '—');
});

test('cột biểu đồ: cao nhất là 1, cột có giá trị không thấp hơn sàn, cột 0 là 0', () => {
  const r = barRatios([
    { day: 'a', solid: 0 },
    { day: 'b', solid: 1 },
    { day: 'c', solid: 100 },
  ]);
  assert.deepEqual(r.map((x) => x.ratio), [0, 0.06, 1]);
  assert.deepEqual(barRatios([{ day: 'a', solid: 0 }]).map((x) => x.ratio), [0]);
  assert.deepEqual(barRatios([]), []);
});

test('đếm ngược đến ngày thi', () => {
  assert.equal(daysUntil('2026-12-17', '2026-12-10'), 7);
  assert.equal(daysUntil('2027-01-01', '2026-12-31'), 1);
  assert.equal(daysUntil('2026-12-10', '2026-12-10'), 0);
  assert.equal(daysUntil('2026-12-07', '2026-12-10'), -3);
  assert.equal(daysUntil(null, '2026-12-10'), null);
  assert.equal(countdownText(7), 'còn 7 ngày');
  assert.equal(countdownText(0), 'hôm nay');
  assert.equal(countdownText(-3), 'đã qua 3 ngày');
  assert.equal(countdownText(null), '');
});

test('tỉ lệ hoàn thành chặng và kẹp phần trăm', () => {
  assert.equal(stageRatio({ words_done: 50, words_total: 100, grammar_done: 0, grammar_total: 0, kanji_done: 50, kanji_total: 100 }), 0.5);
  assert.equal(stageRatio({ words_total: 0, grammar_total: 0, kanji_total: 0, done: true }), 1);
  assert.equal(stageRatio({ words_done: 9, words_total: 3 }), 1);
  assert.equal(ratio(150), 1);
  assert.equal(ratio(-3), 0);
  assert.equal(ratio(25), 0.25);
  assert.equal(ratio(undefined), 0);
});
