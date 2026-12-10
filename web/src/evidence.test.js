import { test } from 'node:test';
import assert from 'node:assert/strict';
import { highlight, evidenceLine } from './evidence.js';

test('tô mục trong đoạn: mục dài khớp trước, phần còn lại giữ nguyên', () => {
  const parts = highlight('学生は学校へ行く。', ['学', '学生', '行く']);
  assert.deepEqual(parts, [
    { text: '学生', mark: true },
    { text: 'は', mark: false },
    { text: '学', mark: true },
    { text: '校へ', mark: false },
    { text: '行く', mark: true },
    { text: '。', mark: false },
  ]);
  assert.deepEqual(highlight('ねこ', []), [{ text: 'ねこ', mark: false }]);
});

test('số liệu trước–sau: không gọi mục đang nhớ là vững', () => {
  const base = { first_day: '2026-12-08', answers_before: 0, answers_now: 3, correct_now: 3, interval_days: 2 };
  assert.equal(
    evidenceLine({ ...base, status: 'đang nhớ' }),
    'chưa học trước 08/12 → 3 lượt, nhớ 3 · lịch giãn 2 ngày · đang nhớ',
  );
  assert.ok(evidenceLine({ ...base, interval_days: 9, status: 'vững' }).endsWith('· vững'));
});
