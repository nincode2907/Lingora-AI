import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  barRatios,
  countdownText,
  daysUntil,
  examCountdown,
  fullDay,
  goalHeadline,
  hasActivity,
  journeyView,
  areaPath,
  nextSolidStep,
  ratio,
  shortDay,
  signed,
  stageRatio,
  storyHeadline,
} from './dash-view.js';

test('rút gọn ngày', () => {
  assert.equal(shortDay('2026-12-09'), '09/12');
  assert.equal(shortDay('lạ'), 'lạ');
  assert.equal(fullDay('2027-07-05'), '05/07/2027');
  assert.equal(fullDay(null), '—');
});

test('cột biểu đồ: cao nhất là 1, cột có giá trị không thấp hơn sàn, cột 0 là 0', () => {
  const r = barRatios([
    { day: 'a', solid: 0 },
    { day: 'b', solid: 1 },
    { day: 'c', solid: 100 },
  ]);
  assert.deepEqual(r.map((x) => x.ratio), [0, 0.06, 1]);
  assert.deepEqual(barRatios([{ day: 'a', solid: 0 }]).map((x) => x.ratio), [0]);
  assert.deepEqual(barRatios([]), []);
});

test('đếm ngược đến ngày thi', () => {
  assert.equal(daysUntil('2026-12-17', '2026-12-10'), 7);
  assert.equal(daysUntil('2027-01-01', '2026-12-31'), 1);
  assert.equal(daysUntil('2026-12-10', '2026-12-10'), 0);
  assert.equal(daysUntil('2026-12-07', '2026-12-10'), -3);
  assert.equal(daysUntil(null, '2026-12-10'), null);
  assert.equal(countdownText(7), 'còn 7 ngày');
  assert.equal(countdownText(0), 'hôm nay');
  assert.equal(countdownText(-3), 'đã qua 3 ngày');
  assert.equal(countdownText(null), '');
});

test('tỉ lệ hoàn thành chặng và kẹp phần trăm', () => {
  assert.equal(stageRatio({ words_done: 50, words_total: 100, grammar_done: 0, grammar_total: 0, kanji_done: 50, kanji_total: 100 }), 0.5);
  assert.equal(stageRatio({ words_total: 0, grammar_total: 0, kanji_total: 0, done: true }), 1);
  assert.equal(stageRatio({ words_done: 9, words_total: 3 }), 1);
  assert.equal(ratio(150), 1);
  assert.equal(ratio(-3), 0);
  assert.equal(ratio(25), 0.25);
  assert.equal(ratio(undefined), 0);
});

test('tiêu đề hành trình theo mục tiêu', () => {
  assert.equal(goalHeadline({ kind: 'jlpt', target_level: 2 }), 'Chinh phục JLPT N2');
  assert.equal(goalHeadline({ kind: 'jlpt', target_level: null }), 'Chinh phục JLPT');
  assert.equal(goalHeadline({ kind: 'documents' }), 'Đọc được tài liệu của bạn');
  assert.equal(goalHeadline({ kind: 'general' }), 'Học tiếng Nhật đều đặn');
  assert.equal(goalHeadline(null), 'Lộ trình của bạn');
});

test('đếm ngược tới kỳ thi', () => {
  assert.equal(examCountdown(207), 'Còn 207 ngày đến kỳ thi');
  assert.equal(examCountdown(0), 'Kỳ thi diễn ra hôm nay');
  assert.equal(examCountdown(-3), 'Kỳ thi đã qua 3 ngày');
  assert.equal(examCountdown(null), '');
});

test('dải hành trình: gộp chặng đã xong, hiện chặng đang ở và hai chặng kế', () => {
  const st = (i, o = {}) => ({ index: i, current: false, done: false, ...o });
  const all = [st(0, { done: true }), st(1, { done: true }), st(2, { current: true }), st(3), st(4), st(5), st(6)];
  const v = journeyView(all);
  assert.equal(v.doneHidden, 2);
  assert.deepEqual(v.items.map((s) => s.index), [2, 3, 4]);
  assert.equal(v.laterHidden, 2);
  const full = journeyView(all, true);
  assert.equal(full.items.length, 7);
  assert.equal(full.doneHidden + full.laterHidden, 0);
  // Chưa có chặng nào là «đang ở» thì lấy chặng chưa xong đầu tiên.
  assert.deepEqual(journeyView([st(0), st(1)]).items.map((s) => s.index), [0, 1]);
  // Xong hết: chỉ còn dòng gộp.
  const done = journeyView([st(0, { done: true }), st(1, { done: true })]);
  assert.equal(done.doneHidden, 2);
  assert.equal(done.items.length, 0);
  assert.deepEqual(journeyView([]), { doneHidden: 0, items: [], laterHidden: 0 });
});

test('câu mở đầu Tiến bộ: người mới, nghỉ 7 ngày, đang học', () => {
  const tab = (key, days, answers = 0, minutes = 0) => ({ key, days_studied: days, answers, minutes });
  const fresh = { total_minutes: 0, solid_now: 0, tabs: [tab('7d', 0), tab('30d', 0)] };
  assert.equal(hasActivity(fresh, { streak: { best: 0 } }), false);
  assert.match(storyHeadline(fresh, { streak: { best: 0, current: 0 } }), /Buổi học đầu tiên/);
  const lapsed = { total_minutes: 90, solid_now: 12, tabs: [tab('7d', 0), tab('30d', 8, 200, 90)] };
  assert.match(storyHeadline(lapsed, { streak: { best: 4, current: 0 } }), /chưa học/);
  const active = { total_minutes: 300, solid_now: 40, tabs: [tab('7d', 4, 120, 80), tab('30d', 12, 400, 300)] };
  assert.equal(storyHeadline(active, { streak: { best: 5, current: 1 } }), '7 ngày qua bạn học 4/7 ngày');
  assert.equal(
    storyHeadline(active, { streak: { best: 5, current: 3 } }),
    '7 ngày qua bạn học 4/7 ngày, đang giữ chuỗi 3 ngày',
  );
});

test('số có dấu', () => {
  assert.equal(signed(34), '+34');
  assert.equal(signed(0), '0');
  assert.equal(signed(-2), '-2');
});

test('mốc «vững» kế tiếp', () => {
  assert.deepEqual(nextSolidStep(0), { target: 10, left: 10, ratio: 0 });
  assert.deepEqual(nextSolidStep(145), { target: 250, left: 105, ratio: 0.58 });
  assert.equal(nextSolidStep(100).target, 250);
  assert.equal(nextSolidStep(1000), null);
});

test('biểu đồ tích luỹ: đường chạy từ trái sang phải, điểm cuối ở đỉnh', () => {
  assert.equal(areaPath([]), null);
  assert.equal(areaPath([{ solid: 0 }, { solid: 0 }]), null);
  const a = areaPath([{ solid: 0 }, { solid: 5 }, { solid: 10 }], 0);
  assert.equal(a.line, 'M0,100 L50,50 L100,0');
  assert.deepEqual(a.last, { x: 100, y: 0 });
  assert.ok(a.area.endsWith('L100,100 L0,100 Z'));
});
