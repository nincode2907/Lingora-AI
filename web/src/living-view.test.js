import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dayVi, forecastCard } from './living-view.js';

test('thẻ lộ trình sống dựng từ forecast_change', () => {
  const c = forecastCard({
    direction: 'earlier',
    days: 3,
    previous: '2029-03-08',
    current: '2029-03-05',
    title: 'Sớm hơn 3 ngày',
    message: 'Dự báo mới sớm hơn 3 ngày so với hôm qua: 08/03/2029 → 05/03/2029.',
    caveat: 'Đây là thay đổi dự báo, không phải cam kết ngày hoàn thành.',
  });
  assert.equal(c.tone, 'good');
  assert.equal(c.previous, '08/03/2029');
  assert.equal(c.current, '05/03/2029');
  assert.equal(c.line, 'Ngày dự kiến đạt mục tiêu sớm hơn 3 ngày: 05/03/2029.');
  assert.deepEqual(c.notes, [c.message], 'không có notes thì dùng cả câu');
  assert.deepEqual(forecastCard({ direction: 'earlier', days: 3, notes: ['Mục tiêu 20 phút mỗi ngày vẫn giữ nguyên.'] }).notes, [
    'Mục tiêu 20 phút mỗi ngày vẫn giữ nguyên.',
  ]);
  const later = forecastCard({ direction: 'later', days: 2, previous: '2029-03-05', current: '2029-03-07', title: 'Muộn hơn 2 ngày' });
  assert.equal(later.tone, 'neutral');
  assert.match(later.line, /muộn hơn 2 ngày/);
});

test('không có thay đổi thì không có thẻ', () => {
  assert.equal(forecastCard(null), null);
  assert.equal(forecastCard({ days: 0 }), null);
  assert.equal(dayVi('bad'), '');
});
