import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dayVi, forecastCard, historyChart } from './living-view.js';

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

test('biểu đồ lịch sử dự báo: cần hai điểm, trục dọc tính từ 0 và giãn ít nhất 4 ngày', () => {
  assert.equal(historyChart(null), null);
  assert.equal(historyChart({ points: [{ date: '2026-12-11', estimated_completion: '2029-03-10', days_earlier: 0 }] }), null);
  const c = historyChart({
    title: 'Sớm hơn 6 ngày',
    summary: 'So với ngày 11/12 …',
    caveat: 'Chỉ so các ngày cùng giả định.',
    days_earlier: 6,
    points: [
      { date: '2026-12-11', estimated_completion: '2029-03-10', days_earlier: 0 },
      { date: '2026-12-12', estimated_completion: '2029-03-08', days_earlier: 2 },
      { date: '2026-12-14', estimated_completion: '2029-03-04', days_earlier: 6 },
    ],
  });
  assert.equal(c.dots.length, 3);
  assert.equal(c.firstLabel, '11/12');
  assert.equal(c.lastLabel, '14/12');
  assert.equal(c.top, 6);
  assert.equal(c.bottom, 0);
  assert.equal(c.zeroY, c.bottomY, 'đường gốc ở đáy khi chỉ sớm hơn');
  assert.equal(c.dots[0].x, c.left);
  assert.equal(c.dots[2].x, c.right);
  assert.ok(c.dots[2].y < c.dots[1].y, 'sớm hơn vẽ cao hơn');
  assert.ok(c.path.startsWith('M'));
  assert.equal(c.tone, 'good');
  assert.equal(c.dots[1].label, '12/12: 08/03/2029');
  const flat = historyChart({
    days_earlier: -1,
    points: [
      { date: '2026-12-11', estimated_completion: '2029-03-10', days_earlier: 0 },
      { date: '2026-12-12', estimated_completion: '2029-03-11', days_earlier: -1 },
    ],
  });
  assert.equal(flat.top - flat.bottom, 4);
  assert.equal(flat.tone, 'neutral');
});
