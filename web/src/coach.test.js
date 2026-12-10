import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  KIND_LABELS,
  canRetry,
  formatDuration,
  groupByKind,
  kindLabel,
  modelLine,
  overridesByKind,
  settingsPayload,
  statusLabel,
} from './coach.js';

test('đủ tên tiếng Việt cho 13 loại việc; mã lạ giữ nguyên', () => {
  assert.equal(Object.keys(KIND_LABELS).length, 13);
  assert.equal(kindLabel('word_enrich'), 'Soạn từ');
  assert.equal(kindLabel('la_lam'), 'la_lam');
});

test('định dạng thời gian gọi', () => {
  assert.equal(formatDuration(null), '—');
  assert.equal(formatDuration(undefined), '—');
  assert.equal(formatDuration(850), '850 ms');
  assert.equal(formatDuration(12_340), '12,3 giây');
  assert.equal(formatDuration(125_000), '2 phút 5 giây');
  assert.equal(formatDuration(180_000), '3 phút');
});

test('dòng model và nút thử lại', () => {
  assert.equal(modelLine({ model: 'gpt-6-luna', reasoning: 'low' }), 'gpt-6-luna · low');
  assert.equal(modelLine({ model: null }), null);
  assert.equal(canRetry({ status: 'failed' }), true);
  assert.equal(canRetry({ status: 'pending', error: 'sai khuôn' }), true);
  assert.equal(canRetry({ status: 'pending', error: null }), false);
  assert.equal(canRetry({ status: 'done' }), false);
  assert.equal(statusLabel({ status: 'pending', error: 'x' }), 'Chờ thử lại');
  assert.equal(statusLabel({ status: 'done' }), 'Xong');
});

test('gom việc theo loại: đếm xong, lỗi, thời gian trung bình của việc có đo', () => {
  const groups = groupByKind([
    { kind: 'word_enrich', status: 'done', duration_ms: 1000 },
    { kind: 'reading_passage', status: 'failed', duration_ms: 30_000 },
    { kind: 'word_enrich', status: 'done', duration_ms: 3000 },
    { kind: 'word_enrich', status: 'pending', error: 'x', duration_ms: null },
  ]);
  assert.deepEqual(groups, [
    { kind: 'word_enrich', total: 3, done: 2, failed: 1, avgMs: 2000 },
    { kind: 'reading_passage', total: 1, done: 0, failed: 1, avgMs: 30_000 },
  ]);
  assert.deepEqual(groupByKind([]), []);
});

test('thân lưu cài đặt bỏ loại việc không đặt riêng', () => {
  const byKind = overridesByKind({
    overrides: [{ kind: 'reading_passage', reasoning: 'high' }],
  });
  assert.deepEqual(byKind, { reading_passage: 'high' });
  byKind.word_enrich = '';
  assert.deepEqual(settingsPayload('gpt-6-luna', 'low', byKind), {
    model: 'gpt-6-luna',
    reasoning: 'low',
    overrides: [{ kind: 'reading_passage', reasoning: 'high' }],
  });
});
