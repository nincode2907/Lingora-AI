import { test } from 'node:test';
import assert from 'node:assert/strict';
import { weekdayIndex, weeks, regularityText, cellTitle } from './calendar.js';

const day = (d, level = 'none') => ({ day: d, level, minutes: 0, counted: false });

test('thứ trong tuần: 2026-12-07 là Thứ Hai, 2026-12-13 là Chủ nhật', () => {
  assert.equal(weekdayIndex('2026-12-07'), 0);
  assert.equal(weekdayIndex('2026-12-13'), 6);
  assert.equal(weekdayIndex('2026-12-09'), 2);
});

test('xếp hàng tuần: đệm ô trống đầu và cuối, mỗi hàng đúng 7 ô', () => {
  // Thứ Tư 2026-12-09 → Thứ Hai 2026-12-14
  const days = ['09', '10', '11', '12', '13', '14'].map((d) => day(`2026-12-${d}`));
  const rows = weeks(days);
  assert.equal(rows.length, 2);
  assert.deepEqual(rows[0].map((c) => c?.day.slice(-2) ?? null), [null, null, '09', '10', '11', '12', '13']);
  assert.deepEqual(rows[1].map((c) => c?.day.slice(-2) ?? null), ['14', null, null, null, null, null, null]);
});

test('danh sách rỗng không có hàng; chữ độ đều đặn và mô tả ô', () => {
  assert.deepEqual(weeks([]), []);
  assert.equal(regularityText({ regular_days: 17, window_days: 28 }), '17/28 ngày');
  assert.equal(cellTitle({ day: '2026-12-08', level: 'goal', minutes: 12 }), '2026-12-08 · Đạt mục tiêu · 12 phút');
  assert.equal(cellTitle({ day: '2026-12-08', level: 'none', minutes: 0 }), '2026-12-08 · Nghỉ');
});
