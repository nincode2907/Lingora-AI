import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatInterval, intervalLabels } from './interval-format.js';

test('phút, giờ, ngày, tháng, năm', () => {
  assert.equal(formatInterval(60), '1 phút');
  assert.equal(formatInterval(600), '10 phút');
  assert.equal(formatInterval(30), '1 phút', 'dưới 1 phút làm tròn lên 1 phút');
  assert.equal(formatInterval(5 * 3600), '5 giờ');
  assert.equal(formatInterval(23.8 * 3600), '1 ngày', 'gần tròn ngày thì ghi ngày');
  assert.equal(formatInterval(86400), '1 ngày');
  assert.equal(formatInterval(4 * 86400), '4 ngày');
  assert.equal(formatInterval(29 * 86400), '29 ngày');
  assert.equal(formatInterval(60 * 86400), '2 tháng');
  assert.equal(formatInterval(350 * 86400), '1 năm', '12 tháng thì ghi năm');
  assert.equal(formatInterval(365 * 86400), '1 năm');
  assert.equal(formatInterval(548 * 86400), '1,5 năm');
});

test('giá trị không hợp lệ cho chuỗi rỗng', () => {
  for (const v of [undefined, null, NaN, -5, '600', Infinity]) assert.equal(formatInterval(v), '');
});

test('nhãn cho 4 nút; thiếu trường thì không có nhãn', () => {
  const card = { next_intervals: { again: 60, hard: 300, good: 600, easy: 4 * 86400 } };
  assert.deepEqual(intervalLabels(card), { again: '1 phút', hard: '5 phút', good: '10 phút', easy: '4 ngày' });
  assert.deepEqual(intervalLabels({}), {});
  assert.deepEqual(intervalLabels(null), {});
  assert.deepEqual(intervalLabels({ next_intervals: { good: 'x', easy: 86400 } }), { easy: '1 ngày' });
});
