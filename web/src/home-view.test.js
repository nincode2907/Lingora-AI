import { test } from 'node:test';
import assert from 'node:assert/strict';
import { followupOf, goalLine, goalName, heroMethod, heroOf, newItemsLabel, planHint, planProgress, planRows, reasonsOf, studiedTitle, studyLine } from './home-view.js';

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

test('hero: chỉ còn một thẻ đến hạn thì nút nói một thẻ, không mở gói 5 phút', () => {
  const h = heroOf(day({ minutes_left: 1, blocks: [block({ key: 'review', total: 9, done_count: 8 })] }), goal);
  assert.equal(h.key, 'due');
  assert.deepEqual(h.primary, { label: 'Ôn 1 thẻ đến hạn', href: '#/review' });
  assert.equal(h.secondary.href, '#/quick');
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

test('hero: xong phần bắt buộc mà chưa đủ số phút thì không nói «đã đủ»', () => {
  const t = day({ levels: { rhythm: true, goal: true }, blocks: [], studied_minutes: 4, goal_minutes: 30, goal_minutes_left: 26 });
  const h = heroOf(t, goal);
  assert.equal(h.title, 'Đã xong phần chính hôm nay.');
  assert.match(h.sub, /Đã học 4\/30 phút/);
  const full = heroOf({ ...t, studied_minutes: 31, goal_minutes_left: 0 }, goal);
  assert.equal(full.title, 'Hôm nay đã đủ.');
});

test('hero: đạt mục tiêu rồi mà thẻ đến hạn mới phát sinh thì chưa nói đủ', () => {
  const t = day({
    levels: { rhythm: true, goal: true },
    plan_done: false,
    minutes_left: 1,
    blocks: [block({ key: 'review', title: 'Ôn thẻ đến hạn', total: 15, done_count: 9, minutes: 1 })],
  });
  const h = heroOf(t, goal);
  assert.equal(h.key, 'almost');
  assert.equal(h.title, 'Sắp xong kế hoạch hôm nay rồi!');
  assert.match(h.sub, /Còn 6 thẻ đến hạn, khoảng 1 phút/);
  assert.equal(h.primary.label, 'Ôn 6 thẻ đến hạn');
});

test('hero: xong buổi ngắn thì nói số phút thật, không nói “5 phút”', () => {
  assert.equal(studiedTitle({ studied_minutes: 11 }), 'Hôm nay sếp đã học 11 phút.');
  assert.equal(studiedTitle({ studied_minutes: 0 }), 'Đã xong buổi học ngắn hôm nay.');
  const h = heroOf(day({ levels: { rhythm: true }, studied_minutes: 11 }), goal);
  assert.equal(h.title, 'Hôm nay sếp đã học 11 phút.');
});

test('planProgress: chỉ phần bắt buộc, bài đọc không kéo tiến độ xuống', () => {
  assert.deepEqual(planProgress({ required_done: 2, required_total: 3 }), { done: 2, total: 3 });
  const t = day({ blocks: [block({ done: true }), block({ key: 'reading', required: false })] });
  assert.deepEqual(planProgress(t), { done: 1, total: 1 });
  assert.deepEqual(planProgress(null), { done: 0, total: 0 });
});

test('planRows: chỉ các khối của máy chủ (Quick không phải một việc), đếm thật', () => {
  const rows = planRows(day());
  assert.equal(rows.length, 1);
  assert.equal(rows[0].meta, '27 thẻ · khoảng 17 phút, gồm phần giới thiệu');
  const done = planRows(day({ levels: { rhythm: true }, blocks: [block({ done: true, done_count: 27 })] }));
  assert.equal(done[0].meta, 'Xong 27 thẻ');
  assert.equal(planRows(null).length, 0);
});

test('planRows: khối học mới nói số mục theo loại', () => {
  const rows = planRows(day({ blocks: [block({ total: 12, minutes: 5 })], new_items: { words: 4, kanji: 2, grammar: 2 } }));
  assert.equal(rows[0].meta, '12 thẻ · 4 từ, 2 chữ Hán và 2 mẫu · khoảng 5 phút, gồm phần giới thiệu');
});

test('newItemsLabel', () => {
  assert.equal(newItemsLabel({ words: 4, kanji: 0, grammar: 1 }), '4 từ và 1 mẫu');
  assert.equal(newItemsLabel({ words: 0, kanji: 3, grammar: 0 }), '3 chữ Hán');
  assert.equal(newItemsLabel({ words: 0, kanji: 0, grammar: 0 }), '');
  assert.equal(newItemsLabel(null), '');
});

test('planHint: thời gian để xong kế hoạch bắt buộc', () => {
  assert.equal(planHint(day()), 'Còn khoảng 17 phút để hoàn thành phần bắt buộc.');
  assert.equal(planHint(day({ levels: { goal: true } })), 'Đã xong phần bắt buộc hôm nay.');
  // Mức của ngày đã đạt nhưng thẻ đến hạn mới phát sinh: chưa báo «đã xong».
  assert.equal(planHint(day({ levels: { goal: true }, plan_done: false })), 'Còn khoảng 17 phút để hoàn thành phần bắt buộc.');
  assert.equal(planHint(day({ minutes_left: 0 })), '');
});

test('studyLine: phút đã học so với mục tiêu thời gian, tách khỏi kế hoạch bắt buộc', () => {
  assert.deepEqual(studyLine(day({ studied_minutes: 6, goal_minutes: 20 })), {
    text: 'Đã học 6/20 phút',
    note: 'còn 14 phút để đạt mục tiêu thời gian',
    pct: 0.3,
  });
  // 5/20 phút: còn 15 phút cho mục tiêu thời gian, còn kế hoạch bắt buộc có thể chỉ còn 6 phút.
  const t = day({ studied_minutes: 5, goal_minutes: 20, goal_minutes_left: 15, minutes_left: 6 });
  assert.equal(studyLine(t).note, 'còn 15 phút để đạt mục tiêu thời gian');
  assert.equal(planHint(t), 'Còn khoảng 6 phút để hoàn thành phần bắt buộc.');
  const over = studyLine(day({ studied_minutes: 25, goal_minutes: 20, goal_minutes_left: 0 }));
  assert.equal(over.pct, 1);
  assert.equal(over.note, 'đã đạt mục tiêu thời gian');
  assert.deepEqual(studyLine(day({ studied_minutes: 4, goal_minutes: null })), { text: 'Đã học 4 phút hôm nay', note: '', pct: null });
  assert.equal(studyLine(day({ studied_minutes: 0, goal_minutes: null })), null);
  assert.equal(studyLine(day()), null);
});

test('followupOf', () => {
  const items = [{ item_id: 1, text: '以上', note: 'Chưa nhớ nghĩa', reason: 'wrong' }];
  assert.deepEqual(followupOf({ followup: { when: 'hôm qua', items } }), { when: 'hôm qua', items });
  assert.equal(followupOf({ followup: null }), null);
  assert.equal(followupOf({ followup: { when: 'hôm qua', items: [] } }), null);
  assert.equal(followupOf(null), null);
});

test('reasonsOf: ba tầng lý do (tóm tắt, dòng lý do, chi tiết điểm)', () => {
  const r = reasonsOf(
    day({
      why_summary: ' Hôm nay ôn 4 thẻ đến hạn để nhớ lâu. ',
      why: ['4 thẻ ôn: lịch FSRS hẹn hôm nay, ôn đúng hạn để nhớ lâu.'],
      picks: [
        { item_id: 1, text: '学生', reason: 'Thuộc phạm vi mục tiêu (N5).', score: { total: 70, parts: [{ code: 'scope', label: 'Thuộc phạm vi mục tiêu (N5)', points: 50 }, { code: 'common', label: 'từ thông dụng', points: 20 }] } },
        { item_id: 2, text: '〜ている', reason: 'Sếp tự thêm.', score: null },
      ],
    }),
  );
  assert.equal(r.summary, 'Hôm nay ôn 4 thẻ đến hạn để nhớ lâu.');
  assert.equal(r.lines.length, 1);
  assert.deepEqual(r.picks[0].parts, [
    { label: 'Thuộc phạm vi mục tiêu (N5)', points: 50 },
    { label: 'từ thông dụng', points: 20 },
  ]);
  assert.equal(r.picks[0].total, 70);
  assert.deepEqual(r.picks[1].parts, []);
  assert.deepEqual(reasonsOf(null), { summary: '', lines: [], picks: [] });
  assert.equal(reasonsOf(day({ why_summary: null })).summary, '');
});

test('chỉ báo phương pháp ở thẻ Hôm nay đi theo việc nút chính mở', () => {
  assert.equal(heroMethod({ primary: { href: '#/quick' } }), 'five-minute-rule');
  assert.equal(heroMethod({ primary: { href: '#/review' } }), 'spaced-repetition');
  assert.equal(heroMethod({ primary: { href: '#/review?mode=new' } }), 'spaced-repetition');
  assert.equal(heroMethod(null), null);
});

test('có kiến thức mới hôm nay: hero mời vào bài học, Lingora Quick là lối ôn nhanh', () => {
  const today = {
    levels: {},
    minutes_left: 18,
    blocks: [{ key: 'new', title: 'Học mới', total: 12, done_count: 0, done: false, required: true, link: '#/review' }],
    picks: [
      { item_id: 3, kind: 'grammar', text: '～が', meaning: 'đánh dấu chủ ngữ' },
      { item_id: 1, kind: 'word', text: '大人', reading: 'おとな', meaning: 'người lớn' },
    ],
  };
  const h = heroOf(today, null);
  assert.equal(h.key, 'lesson');
  assert.equal(h.title, 'Hôm nay mình học mẫu ～が.');
  assert.equal(h.primary.label, 'Bắt đầu bài học hôm nay · khoảng 18 phút');
  assert.equal(h.primary.href, '#/review');
  assert.deepEqual(h.secondary, { label: 'Chỉ có 5 phút? Ôn nhanh', href: '#/quick' });
  // Không có mục mới thì vẫn là lời mời 5 phút như cũ.
  assert.equal(heroOf({ levels: {}, blocks: [], picks: [] }, null).key, 'start');
});
