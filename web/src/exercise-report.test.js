import { test } from 'node:test';
import assert from 'node:assert/strict';
import { reportSummary, reasonError, MAX_REPORT_REASON } from './exercise-report.js';
import { canReportExercise } from './review-session.js';

test('lời xác nhận chỉ nêu việc máy chủ đã làm', () => {
  const s = reportSummary({
    voided: true,
    rescheduled: true,
    replayed: 2,
    mistake_withdrawn: true,
    refill_queued: true,
    insights_invalidated: 1,
  });
  assert.ok(s.lines.includes('Em đã bỏ 1 nhận định dựa trên lượt này.'));
  assert.equal(s.title, 'Cảm ơn sếp đã báo, em đã xử lý bài này.');
  assert.ok(s.lines.some((l) => l.includes('tính lại 2 lượt')));
  assert.ok(s.lines.includes('Đã rút câu sai khỏi hồ sơ lỗi.'));
  assert.ok(s.lines.includes('Em đang soạn bài thay thế ở nền.'));
  assert.ok(s.lines.includes('Thời gian sếp đã học vẫn được tính.'));
  const plain = reportSummary({ voided: true, rescheduled: true, replayed: 0, mistake_withdrawn: false, refill_queued: false });
  assert.ok(plain.lines.includes('Đã đưa lịch ôn của thẻ về như trước câu này.'));
  assert.ok(!plain.lines.some((l) => l.includes('hồ sơ lỗi')));
  assert.ok(!plain.lines.some((l) => l.includes('bài thay thế')));
  assert.ok(!plain.lines.some((l) => l.includes('nhận định')));
});

test('báo lần hai không nói lại là đã xử lý', () => {
  assert.equal(reportSummary({ voided: false }).title, 'Bài này đã được báo trước đó.');
  assert.deepEqual(reportSummary(null), { title: '', lines: [] });
});

test('chỉ báo được bài ngữ pháp đã lưu, đã ghi lượt, chưa báo', () => {
  assert.equal(canReportExercise({ logId: 3, exerciseId: 9, reported: false }), true);
  assert.equal(canReportExercise({ logId: 3, exerciseId: null }), false);
  assert.equal(canReportExercise({ logId: null, exerciseId: 9 }), false);
  assert.equal(canReportExercise({ logId: 3, exerciseId: 9, reported: true }), false);
  assert.equal(canReportExercise(null), false);
});

test('lý do dài quá thì báo lỗi', () => {
  assert.equal(reasonError(''), '');
  assert.equal(reasonError('は cũng đúng'), '');
  assert.match(reasonError('a'.repeat(MAX_REPORT_REASON + 1)), /dài quá/);
});
