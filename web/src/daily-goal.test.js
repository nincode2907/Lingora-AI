import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dayLevel, clampPercent, goalHint } from './daily-goal.js';

test('mức của ngày: đạt mục tiêu > đã học > giữ nhịp > chưa học; học thêm chỉ khi đã đạt', () => {
  assert.equal(dayLevel({ studied: true, rhythm: true, goal: true }), 'goal');
  assert.equal(dayLevel({ studied: true, rhythm: true, goal: true }, true), 'extra');
  assert.equal(dayLevel({ studied: true, rhythm: true, goal: false }, true), 'studied');
  assert.equal(dayLevel({ studied: false, rhythm: true, goal: false }), 'rhythm');
  assert.equal(dayLevel({ studied: false, rhythm: false, goal: false }), 'none');
  assert.equal(dayLevel(null), 'none');
});

test('clampPercent kẹp 0–100 và chịu được giá trị lạ', () => {
  assert.equal(clampPercent(-5), 0);
  assert.equal(clampPercent(140), 100);
  assert.equal(clampPercent(33.4), 33);
  assert.equal(clampPercent(undefined), 0);
});

test('câu nhắc dưới thanh theo trạng thái', () => {
  assert.match(goalHint({ has_goal: false }), /Chưa chọn mục tiêu/);
  assert.match(goalHint({ has_goal: true, levels: { goal: true } }), /Đã đạt/);
  assert.match(goalHint({ has_goal: true, levels: {}, minutes_left: 12 }), /12 phút/);
});
