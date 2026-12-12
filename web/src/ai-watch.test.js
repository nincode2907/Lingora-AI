import test from 'node:test';
import assert from 'node:assert/strict';
import { activeCount, doneMessage, freshDone, latestFinish } from './ai-watch.js';

const jobs = {
  recent: [
    { kind: 'coach_pace', status: 'pending', error: 'sai khuôn', finished_at: null },
    { kind: 'grammar_lesson', status: 'running', finished_at: null },
    { kind: 'word_enrich', status: 'pending', error: null, finished_at: null },
    { kind: 'path_units', status: 'done', finished_at: '2026-12-12T03:10:00.000Z' },
    { kind: 'word_enrich', status: 'done', finished_at: '2026-12-12T03:05:00.000Z' },
  ],
};

test('việc đang chạy: chờ thử lại sau lỗi không tính (không hỏi dày mãi vì một việc kẹt)', () => {
  assert.equal(activeCount(jobs), 2);
  assert.equal(activeCount(null), 0);
});

test('việc vừa xong tính từ mốc; lần hỏi đầu chưa có mốc thì không báo gì', () => {
  assert.deepEqual(freshDone(jobs, ''), []);
  assert.deepEqual(freshDone(jobs, '2026-12-12T03:06:00.000Z').map((j) => j.kind), ['path_units']);
  assert.equal(latestFinish(jobs), '2026-12-12T03:10:00.000Z');
  assert.equal(latestFinish({ recent: [] }, 'x'), 'x');
});

test('thông báo chỉ cho việc đáng báo; soạn trước nghĩa và chat thì cập nhật lặng lẽ', () => {
  assert.equal(doneMessage([{ kind: 'path_units' }], 'Lingora Coach'), 'Lingora Coach vừa soạn xong các Unit của lộ trình. Màn hình đã cập nhật.');
  assert.equal(doneMessage([{ kind: 'word_enrich' }, { kind: 'coach_chat_answer' }]), '');
  assert.equal(
    doneMessage([{ kind: 'coach_daily' }, { kind: 'grammar_lesson' }, { kind: 'reading_passage' }]),
    'Lingora Coach vừa soạn xong lời nhắn hôm nay, bài giảng ngữ pháp và việc khác. Màn hình đã cập nhật.',
  );
});
