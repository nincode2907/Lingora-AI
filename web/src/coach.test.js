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
  modelsByKind,
  settingsPayload,
  statusLabel,
  summarizeJob,
  plainReason,
  lastProblem,
  isPreparing,
  preparingSummary,
} from './coach.js';

test('đủ tên tiếng Việt cho 26 loại việc; mã lạ giữ nguyên', () => {
  assert.equal(Object.keys(KIND_LABELS).length, 26);
  assert.equal(kindLabel('word_gloss'), 'Dịch nhanh nghĩa từ');
  assert.equal(kindLabel('coach_weekly'), 'Tổng kết tuần');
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

test('model riêng theo loại việc đi và về nguyên vẹn; chỉ đặt model thì mức suy luận theo mức chung', () => {
  const settings = {
    overrides: [
      { kind: 'coach_chat_answer', reasoning: 'medium', model: 'gpt-6-sol' },
      { kind: 'reading_passage', reasoning: 'high' },
    ],
  };
  assert.deepEqual(modelsByKind(settings), { coach_chat_answer: 'gpt-6-sol' });
  const payload = settingsPayload('gpt-6-luna', 'low', overridesByKind(settings), modelsByKind(settings));
  assert.deepEqual(payload.overrides, [
    { kind: 'coach_chat_answer', reasoning: 'medium', model: 'gpt-6-sol' },
    { kind: 'reading_passage', reasoning: 'high' },
  ]);
  assert.deepEqual(settingsPayload('gpt-6-luna', 'low', { path_units: '' }, { path_units: 'gpt-6-astra' }).overrides, [
    { kind: 'path_units', reasoning: 'low', model: 'gpt-6-astra' },
  ]);
});

test('tóm tắt việc bằng lời thường, không lộ danh sách mã', () => {
  const j = { kind: 'reading_passage', input_key: 'learned:13362,13374,13377,13417,13418' };
  assert.equal(summarizeJob(j), 'Viết bài đọc từ 5 từ đã học');
  assert.ok(!summarizeJob(j).includes('13362'));
  assert.equal(summarizeJob({ kind: 'kanji_enrich', input_key: 'item:5' }), 'Soạn nghĩa và mẹo nhớ cho một chữ kanji');
  assert.equal(summarizeJob({ kind: 'la_lam', input_key: '' }), 'la_lam');
});

test('lý do và nhóm “đang chuẩn bị”', () => {
  const e = 'kết quả sai khuôn, đã bỏ: đoạn văn cần 150–400 ký tự, có 85';
  assert.equal(lastProblem({ error: e }), 'đoạn văn quá ngắn (85/150 ký tự)');
  assert.equal(plainReason({ error: e }), 'Lần trước: đoạn văn quá ngắn (85/150 ký tự).');
  assert.equal(lastProblem({ error: 'đoạn văn cần 150–400 ký tự, có 450' }), 'đoạn văn quá dài (450/400 ký tự)');
  assert.equal(lastProblem({ error: 'kết quả sai khuôn' }), 'kết quả chưa đúng yêu cầu nên bị bỏ');
  assert.equal(plainReason({ error: null }), 'Việc chưa hoàn tất.');
  assert.equal(isPreparing({ status: 'pending', error: null }), true);
  assert.equal(isPreparing({ status: 'pending', error: 'x' }), false);
  assert.equal(isPreparing({ status: 'running' }), true);
  assert.equal(isPreparing({ status: 'done' }), false);
});

test('“đang chuẩn bị” và “cần thử lại” nhất quán: việc chờ có lỗi không đếm là đang chuẩn bị', () => {
  const jobs = {
    counts: { pending: 3, running: 1, done: 9, failed: 1 },
    recent: [
      { id: 1, kind: 'word_enrich', status: 'running', error: null },
      { id: 2, kind: 'word_enrich', status: 'pending', error: null },
      { id: 3, kind: 'reading_passage', status: 'pending', error: 'sai khuôn' },
      { id: 4, kind: 'kanji_enrich', status: 'failed', error: 'hết giờ' },
      { id: 5, kind: 'word_enrich', status: 'done', error: null },
    ],
  };
  const s = preparingSummary(jobs);
  assert.equal(s.preparing, 2);
  assert.equal(s.retry, 2);
  assert.equal(jobs.recent.filter(isPreparing).length, s.preparing);
  // 3 chờ + 1 chạy = 4; trừ 1 chờ có lỗi và 2 đang chuẩn bị còn 1 việc ngoài danh sách gần nhất.
  assert.equal(s.others, 1);
  assert.deepEqual(preparingSummary(null), { preparing: 0, retry: 0, others: 0 });
});
