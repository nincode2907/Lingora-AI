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

test('thông báo nói rõ cái gì đã sẵn sàng; soạn trước nghĩa và chat thì cập nhật lặng lẽ', () => {
  assert.deepEqual(doneMessage([{ kind: 'grammar_lesson', subject: '〜に（người nhận）' }], 'Lingora Coach'), {
    title: 'Lingora Coach đã chuẩn bị xong bài học',
    text: 'Bài ngữ pháp 〜に（người nhận） đã sẵn sàng.',
  });
  assert.equal(doneMessage([{ kind: 'word_enrich' }, { kind: 'coach_chat_answer' }]), null);
  // Nhiều việc xong cùng lúc: chỉ báo việc đứng đầu (không báo dồn dập).
  assert.equal(
    doneMessage([{ kind: 'path_units' }, { kind: 'reading_passage' }, { kind: 'coach_daily' }]).title,
    'Lingora Coach đã viết lời nhắn hôm nay',
  );
  assert.doesNotMatch(JSON.stringify(doneMessage([{ kind: 'coach_pace' }])), /AI|việc/);
});
