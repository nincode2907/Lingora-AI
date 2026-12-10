import { test } from 'node:test';
import assert from 'node:assert/strict';
import { goalLine, goalName, heroOf, planHint, planRows } from './home-view.js';

const goal = { kind: 'jlpt', target_level: 2, exam_date: '2027-12-06' };
const block = (o) => ({ key: 'new', title: 'Học mới', done_count: 0, total: 27, minutes: 17, done: false, required: true, link: '#/review', ...o });
const day = (o = {}) => ({ levels: { studied: false, rhythm: false, goal: false }, blocks: [block()], minutes_left: 17, ...o });

test('goalName và goalLine', () => {
  assert.equal(goalName(goal), 'JLPT N2');
  assert.equal(goalName({ kind: 'general' }), 'Học đều mỗi ngày');
  assert.deepEqual(goalLine(goal, '2026-12-10'), { name: 'JLPT N2', countdown: 'Còn 361 ngày đến kỳ thi', examDate: '06/12/2027' });
  assert.equal(goalLine({ kind: 'general' }, '2026-12-10').countdown, '');
  assert.equal(goalLine(null, '2026-12-10'), null);
});

test('hero: chưa học thì mời bắt đầu 5 phút, nối với mục tiêu', () => {
  const h = heroOf(day(), goal);
  assert.equal(h.key, 'start');
  assert.equal(h.title, 'Chỉ 5 phút thôi.');
  assert.match(h.sub, /JLPT N2/);
  assert.deepEqual(h.primary, { label: 'Bắt đầu học', href: '#/quick' });
});

test('hero: không có mục tiêu vẫn mời học', () => {
  const h = heroOf(day(), null);
  assert.equal(h.primary.href, '#/quick');
  assert.doesNotMatch(h.sub, /undefined|null/);
});

test('hero: xong 5 phút mà còn thẻ đến hạn thì chuyển sang ôn', () => {
  const t = day({ levels: { rhythm: true }, blocks: [block({ key: 'review', title: 'Ôn thẻ đến hạn', total: 12, done_count: 4, minutes: 3 }), block()] });
  const h = heroOf(t, goal);
  assert.equal(h.key, 'continue-due');
  assert.equal(h.primary.label, 'Ôn 8 thẻ đến hạn');
  assert.equal(h.secondary.href, '#/quick');
});

test('hero: xong 5 phút, chỉ còn bài mới', () => {
  const h = heroOf(day({ levels: { rhythm: true } }), goal);
  assert.equal(h.key, 'continue-new');
  assert.equal(h.primary.label, 'Học 27 thẻ mới');
});

test('hero: đã đạt mục tiêu thì nói đủ rồi', () => {
  const h = heroOf(day({ levels: { rhythm: true, goal: true }, blocks: [] }), goal);
  assert.equal(h.key, 'goal');
  assert.equal(h.title, 'Hôm nay đã đủ.');
  assert.equal(h.primary.label, 'Học thêm 5 phút');
});

test('planRows: buổi 5 phút rồi các khối, đếm thật', () => {
  const rows = planRows(day());
  assert.equal(rows.length, 2);
  assert.equal(rows[0].done, false);
  assert.equal(rows[1].meta, '27 thẻ · khoảng 17 phút');
  const done = planRows(day({ levels: { rhythm: true }, blocks: [block({ done: true, done_count: 27 })] }));
  assert.equal(done[0].meta, 'Đã xong');
  assert.equal(done[1].meta, 'Xong 27 thẻ');
  assert.equal(planRows(null).length, 0);
});

test('planHint', () => {
  assert.equal(planHint(day()), 'Còn khoảng 17 phút để đạt mục tiêu hôm nay.');
  assert.equal(planHint(day({ levels: { goal: true } })), 'Đã đạt mục tiêu hôm nay.');
  assert.equal(planHint(day({ minutes_left: 0 })), '');
});
