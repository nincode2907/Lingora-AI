import { test } from 'node:test';
import assert from 'node:assert/strict';
import { appendEntry, findGaps, MAX } from './lesson-trace.js';

test('nhật ký chỉ giữ số dòng mới nhất', () => {
  let list = [];
  for (let i = 0; i < MAX + 5; i++) list = appendEntry(list, { i });
  assert.equal(list.length, MAX);
  assert.equal(list[0].i, 5);
});

test('tìm chỗ đứt: đã nhận bản mới mà màn vẫn hiện bản cũ', () => {
  const list = [
    { step: 'response', item: 7, revision: 'r1' },
    { step: 'render', item: 7, revision: 'r1' },
    { step: 'response', item: 7, revision: 'r2' },
    { step: 'render', item: 7, revision: 'r1', at: 't' },
    // Trả lời đến muộn bị bỏ thì không tính.
    { step: 'response', item: 8, revision: 'old', stale: true },
    { step: 'render', item: 8, revision: 'new' },
  ];
  assert.deepEqual(findGaps(list), [{ item: 7, revision: 'r2', at: 't' }]);
});
