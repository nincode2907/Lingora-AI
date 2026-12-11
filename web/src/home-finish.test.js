import { test } from 'node:test';
import assert from 'node:assert/strict';
import { minutesText, quickDone, weekBar } from './home-finish.js';

const day = (d, level = 'none') => ({ day: d, level, minutes: 0 });

test('quickDone dùng số thật của buổi', () => {
  const s = { minutes: 3, cards_reviewed: 8, new_items: 1, answers: 9 };
  const v = quickDone(s);
  assert.equal(v.title, 'Thêm một bước tiến.');
  assert.equal(v.sub, 'Xong buổi hôm nay · 3 phút.');
  assert.deepEqual(v.stats.map((x) => x.value), [3, 8, 1]);
  assert.equal(quickDone(null, 4).sub, 'Hôm nay sếp đã trả lời 4 câu.');
  assert.deepEqual(quickDone(null).stats, []);
});

test('quickDone: chưa đạt mục tiêu ngày thì chỉ là xong buổi học', () => {
  const s = { minutes: 2, cards_reviewed: 5, new_items: 0, goal_reached: false };
  assert.equal(quickDone(s).title, 'Xong buổi học');
  assert.equal(quickDone(s).sub, 'Buổi này · 2 phút.');
  assert.equal(quickDone({ ...s, goal_reached: true }).title, 'Thêm một bước tiến.');
});

test('minutesText', () => {
  assert.equal(minutesText(1), '1 phút');
  assert.equal(minutesText(0), 'chưa đến 1 phút');
});

test('weekBar: tuần bắt đầu Thứ Hai, ngày chưa tới để trống', () => {
  // 2026-12-10 là Thứ Năm: tuần là 07, 08, 09, 10 (đã có) và 11, 12, 13 (chưa tới).
  const cal = [day('2026-12-05', 'goal'), day('2026-12-06', 'goal'), day('2026-12-07', 'goal'), day('2026-12-08'), day('2026-12-09', 'studied'), day('2026-12-10', 'rhythm')];
  const w = weekBar(cal);
  assert.equal(w.segments.length, 7);
  assert.deepEqual(w.segments.map((s) => s.on), [true, false, true, true, false, false, false]);
  assert.deepEqual(w.segments.map((s) => s.future), [false, false, false, false, true, true, true]);
  assert.equal(w.segments[3].today, true);
  assert.equal(w.studied, 3);
});

test('weekBar: lịch ngắn (mới bắt đầu giữa tuần) vẫn đủ 7 ô', () => {
  const w = weekBar([day('2026-12-10', 'rhythm')]);
  assert.equal(w.segments.length, 7);
  assert.equal(w.studied, 1);
  assert.equal(w.segments[3].on, true);
  assert.equal(weekBar([]), null);
});
