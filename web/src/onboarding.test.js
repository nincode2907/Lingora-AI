import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startState, MODE_CHANGE, MODE_FIRST, localToday, examMin, shouldOpenSurvey, surveyUnfinished } from './onboarding.js';

const goal = { kind: 'jlpt', target_level: 4, minutes_per_day: 20, skipped_skills: [] };

test('chưa có mục tiêu: khảo sát lần đầu từ form', () => {
  assert.deepEqual(startState({ goal: null }), { mode: MODE_FIRST, step: 'form' });
  assert.deepEqual(startState(null), { mode: MODE_FIRST, step: 'form' });
});

test('tải lại giữa bài dò (đã có mục tiêu, lộ trình chưa chốt): vẫn làm bài dò, không thành “đổi mục tiêu”', () => {
  const s = startState({ goal, survey_pending: true, placement_done: false });
  assert.deepEqual(s, { mode: MODE_FIRST, step: 'form' });
});

test('tải lại sau khi nộp bài dò mà chưa lập lộ trình: sang bước “Lập lộ trình”', () => {
  const s = startState({ goal, survey_pending: true, placement_done: true });
  assert.deepEqual(s, { mode: MODE_FIRST, step: 'result' });
});

test('lộ trình đã chốt: đổi mục tiêu', () => {
  assert.deepEqual(startState({ goal, survey_pending: false, placement_done: true }), {
    mode: MODE_CHANGE,
    step: 'form',
  });
});

test('ngày thi: không chọn được ngày đã qua, trừ khi giữ nguyên ngày thi cũ', () => {
  assert.equal(localToday(new Date(2026, 11, 3, 23, 30)), '2026-12-03');
  assert.equal(examMin(null, '2026-12-10'), '2026-12-10');
  assert.equal(examMin('2027-07-05', '2026-12-10'), '2026-12-10');
  assert.equal(examMin('2026-07-05', '2026-12-10'), '2026-07-05');
});

test('mở app ở màn chính khi kho trống (chưa có mục tiêu): vào thẳng khảo sát', () => {
  assert.equal(shouldOpenSurvey({ goal: null, survey_pending: false, placement_done: false }, 'home'), true);
});

test('mở bằng liên kết sâu hay đang ở khảo sát thì không chuyển, dù kho trống', () => {
  for (const name of ['sources', 'ai', 'onboarding', 'review', 'quick', 'kanji']) {
    assert.equal(shouldOpenSurvey({ goal: null }, name), false, name);
  }
});

test('đã có mục tiêu: không tự chuyển (khảo sát dở chỉ hiện nút trên màn chính, đã chốt thì vào Home)', () => {
  assert.equal(shouldOpenSurvey({ goal, survey_pending: true, placement_done: false }, 'home'), false);
  assert.equal(shouldOpenSurvey({ goal, survey_pending: true, placement_done: true }, 'home'), false);
  assert.equal(shouldOpenSurvey({ goal, survey_pending: false, placement_done: true }, 'home'), false);
});

test('/goal lỗi (meta null hay không có): ở lại màn chính, không chặn', () => {
  assert.equal(shouldOpenSurvey(null, 'home'), false);
  assert.equal(shouldOpenSurvey(undefined, 'home'), false);
});

test('surveyUnfinished: chưa có mục tiêu hoặc lộ trình chưa chốt thì còn nút khảo sát', () => {
  assert.equal(surveyUnfinished({ has_goal: false, survey_pending: false }), true);
  assert.equal(surveyUnfinished({ has_goal: true, survey_pending: true }), true);
  assert.equal(surveyUnfinished({ has_goal: true, survey_pending: false }), false);
  assert.equal(surveyUnfinished(null), false);
});
