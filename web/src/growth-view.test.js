import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  stageOf,
  sectionFlags,
  heroSentence,
  heroPeriod,
  firstStableRatio,
  daysSince,
  seriesPath,
  seriesAxis,
  countAt,
  radarGeometry,
  percentText,
  skillDelta,
  skillLine,
  selfRatedText,
  skillFill,
  weekdayIndex,
  lastDays,
  heatGrid,
  visibleRanges,
  heatSpan,
  cellAria,
  heatStats,
  kindsText,
  dayLines,
  proofView,
  weeklyEvidenceView,
  firstStepsList,
  newMilestones,
  metricView,
  coachMode,
  topInsights,
} from './growth-view.js';

const skill = (key, o = {}) => ({ key, label: key, value: null, prev: null, answers: 0, need: 20, enough: false, ...o });
const hero = (key, o = {}) => ({
  key,
  from: '2026-12-04',
  to: '2026-12-10',
  stable_now: 0,
  stable_start: 0,
  stabilised: { words: 0, kanji: 0, grammar: 0, total: 0 },
  minutes: 0,
  days_studied: 0,
  answers: 0,
  series: [],
  ...o,
});
const NEW = { rhythm: { total_days: 0 }, progress: { sessions: 0, solid_now: 0 }, skills: [], hero: [hero('today')], journey: [{ at: 'x' }] };

test('người mới: chỉ có nhật ký, không hiện số hay biểu đồ rỗng', () => {
  assert.equal(stageOf(NEW), 'new');
  const f = sectionFlags(NEW, { coachOk: true, weekly: { report: null, needs: 'Cần ít nhất 3 ngày' } });
  assert.equal(f.hero, false);
  assert.equal(f.chart, false);
  assert.equal(f.radar, false);
  assert.equal(f.heatmap, false);
  assert.equal(f.details, false);
  assert.equal(f.weekly, false);
  assert.equal(f.proof, false);
  assert.equal(f.journal, true);
});

test('mới học vài ngày: có phần mở đầu và lịch, chưa có biểu đồ, radar, tuần', () => {
  const d = { ...NEW, rhythm: { total_days: 2 }, progress: { sessions: 1, solid_now: 0 } };
  const f = sectionFlags(d, { coachOk: true, weekly: { report: null, needs: 'x' } });
  assert.equal(f.hero, true);
  assert.equal(f.heatmap, true);
  assert.equal(f.chart, false);
  assert.equal(f.tiles, false);
  assert.equal(f.radar, false);
  assert.equal(f.weekly, true, 'có “cần thêm” của Coach');
  assert.equal(sectionFlags(d, { coachOk: false, weekly: null }).weekly, false, 'Coach 404 thì ẩn');
});

test('có kiến thức ổn định thì có biểu đồ và ba ô; radar cần từ 3 trục đủ dữ liệu', () => {
  const d = {
    ...NEW,
    rhythm: { total_days: 20 },
    progress: { sessions: 9, solid_now: 12 },
    hero: [hero('today', { stable_now: 12 })],
    skills: [skill('a', { enough: true, value: 0.8 }), skill('b', { enough: true, value: 0.5 }), skill('c')],
  };
  const f = sectionFlags(d, {});
  assert.equal(f.chart, true);
  assert.equal(f.tiles, true);
  assert.equal(f.radar, false);
  d.skills[2] = skill('c', { enough: true, value: 0.4 });
  assert.equal(sectionFlags(d, {}).radar, true);
});

test('câu mở đầu theo kỳ: có thêm, đang học, chưa học', () => {
  assert.match(heroSentence(hero('7d', { stabilised: { total: 5 }, days_studied: 4 })), /7 ngày qua sếp học 4\/7 ngày, có thêm 5 kiến thức ghi nhớ ổn định/);
  assert.equal(heroSentence(hero('today', { stabilised: { total: 2 } })), 'Hôm nay sếp có thêm 2 kiến thức ghi nhớ ổn định.');
  assert.match(heroSentence(hero('30d', { minutes: 40, days_studied: 6, answers: 80 })), /30 ngày qua sếp học 6\/30 ngày, 40 phút/);
  assert.match(heroSentence(hero('today')), /chưa học/);
  // Mục mới học hôm nay chưa ổn định: câu nói rõ số mục mới học, không để «+0» như chưa học gì.
  const fresh = heroSentence(hero('today', { minutes: 9, answers: 24, started: { words: 6, kanji: 3, grammar: 1, total: 10 } }));
  assert.match(fresh, /bắt đầu học 10 mục mới \(6 từ vựng · 3 kanji · 1 mẫu ngữ pháp\)/);
  assert.match(fresh, /ôn cách ngày/);
  assert.equal(heroSentence(null), '');
  assert.equal(heroPeriod({ hero: [hero('7d')] }, '7d').key, '7d');
  assert.equal(heroPeriod({ hero: [] }, '7d'), null);
});

test('thanh tới mục ổn định đầu tiên theo số ngày từ lần học đầu', () => {
  assert.equal(daysSince('2026-12-10', '2026-12-10'), 1);
  assert.equal(daysSince('2026-12-07', '2026-12-10'), 4);
  assert.equal(daysSince(null, '2026-12-10'), 0);
  assert.equal(firstStableRatio('2026-12-04', '2026-12-10'), 1);
  assert.ok(Math.abs(firstStableRatio('2026-12-08', '2026-12-10') - 3 / 7) < 1e-9);
});

test('đường tích luỹ: chạy từ trái sang phải, điểm cuối ở đỉnh, thay đổi nhỏ không thành dốc đứng', () => {
  assert.equal(seriesPath([{ value: 1 }]), null);
  const p = seriesPath([{ value: 10 }, { value: 12 }, { value: 14 }], { w: 100, h: 40, pad: 4, minSpan: 4 });
  assert.ok(p.line.startsWith('M0,'));
  assert.equal(p.last.x, 100);
  // Điểm cuối cao nhất: y = pad; điểm đầu thấp nhất: y = h − pad.
  assert.equal(p.last.y, 4);
  assert.ok(p.line.startsWith('M0,36'));
  // Chênh 2 trên thang tối thiểu 4: đường đi lên nhưng chỉ nửa chiều cao.
  const small = seriesPath([{ value: 10 }, { value: 12 }]);
  assert.equal(small.last.y, 20);
});

test('trục đường tích luỹ', () => {
  assert.deepEqual(seriesAxis({ key: 'today' }), ['0:00', 'Bây giờ']);
  assert.deepEqual(seriesAxis({ key: '7d', from: '2026-12-04' }), ['04/12', 'Hôm nay']);
});

test('đếm lên: từ giá trị cũ tới mới, kẹp ở hai đầu', () => {
  assert.equal(countAt(0, 40, 0), 0);
  assert.equal(countAt(0, 40, 1), 40);
  assert.equal(countAt(10, 0, 1), 0);
  assert.ok(countAt(0, 100, 0.5) > 50, 'ease-out: nửa thời gian đã quá nửa');
  assert.equal(countAt(0, 40, 5), 40);
});

test('radar: trục thiếu dữ liệu không thành 0; đa giác cần từ 3 trục', () => {
  const skills = [
    skill('a', { enough: true, value: 1, prev: 0.5 }),
    skill('b', { enough: true, value: 0.5, prev: 0.5 }),
    skill('c', { enough: true, value: 0.2, prev: null }),
    skill('d', { answers: 5 }),
    skill('e'),
    skill('f'),
  ];
  const g = radarGeometry(skills, { cx: 100, cy: 100, r: 50, labelGap: 10 });
  assert.equal(g.axes.length, 6);
  assert.equal(g.axes[0].x, 100, 'trục đầu thẳng lên');
  assert.equal(g.axes[0].y, 50);
  assert.equal(g.axes[0].anchor, 'middle');
  assert.equal(g.rings.length, 4);
  assert.ok(g.polygon.startsWith('M100,50') && g.polygon.endsWith('Z'));
  assert.equal(g.polygon.split('L').length, 3, 'chỉ ba đỉnh');
  assert.equal(g.prevPolygon, null, 'chỉ 2 trục có số cũ');
  const none = radarGeometry([skill('a'), skill('b'), skill('c')]);
  assert.equal(none.polygon, null);
  assert.equal(radarGeometry([]).axes.length, 0);
});

test('chữ kỹ năng: số, thay đổi, chưa đủ dữ liệu', () => {
  assert.equal(percentText(0.724), '72%');
  assert.equal(percentText(null), '—');
  assert.deepEqual(skillDelta({ value: 0.8, prev: 0.72 }), { text: '+8 điểm', tone: 'up' });
  assert.deepEqual(skillDelta({ value: 0.5, prev: 0.6 }), { text: '−10 điểm', tone: 'down' });
  assert.deepEqual(skillDelta({ value: 0.5, prev: 0.5 }), { text: 'giữ nguyên', tone: 'flat' });
  assert.equal(skillDelta({ value: 0.5, prev: null }), null);
  assert.equal(skillLine(skill('a', { enough: true, value: 0.9 })), '90%');
  assert.equal(skillLine(skill('a', { answers: 12 })), 'chưa đủ dữ liệu · 12/20 câu kiểm chứng');
  assert.equal(skillLine(skill('a', { answers: 99 })), 'chưa đủ dữ liệu · 20/20 câu kiểm chứng');
  assert.equal(skillFill(skill('a', { answers: 5 })), 0.25);
  assert.equal(skillFill(skill('a', { answers: 50 })), 1);
});

const cell = (day, o = {}) => ({ day, activity: 0, minutes: 0, answers: 0, rest: false, ...o });

test('lưới lịch: cột là tuần Thứ Hai → Chủ nhật, đệm ô trống đầu và cuối', () => {
  assert.equal(weekdayIndex('2026-12-07'), 0);
  assert.equal(weekdayIndex('2026-12-13'), 6);
  const days = ['09', '10', '11', '12', '13', '14'].map((d) => cell(`2026-12-${d}`));
  const g = heatGrid(days);
  assert.equal(g.columns.length, 2);
  assert.deepEqual(g.columns[0].map((c) => c?.day.slice(-2) ?? null), [null, null, '09', '10', '11', '12', '13']);
  assert.deepEqual(g.columns[1].map((c) => c?.day.slice(-2) ?? null), ['14', null, null, null, null, null, null]);
  assert.deepEqual(heatGrid([]), { columns: [], months: [] });
});

test('nhãn tháng ở cột có mùng 1 và không chồng nhau', () => {
  const days = [];
  for (let i = 0; i < 70; i += 1) {
    const d = new Date(Date.UTC(2026, 9, 1 + i)); // từ 01/10
    days.push(cell(d.toISOString().slice(0, 10)));
  }
  const g = heatGrid(days);
  assert.deepEqual(g.months.map((m) => m.label), ['Th10', 'Th11', 'Th12']);
  assert.ok(g.months.every((m, i) => i === 0 || m.col - g.months[i - 1].col >= 2));
});

test('lấy N ngày cuối và các khoảng được hiện theo độ dài lịch sử', () => {
  const list = Array.from({ length: 365 }, (_, i) => cell(`d${i}`));
  assert.equal(lastDays(list, 30).length, 30);
  assert.equal(lastDays(list, 30)[29].day, 'd364');
  assert.equal(lastDays(list.slice(0, 10), 90).length, 10);
  assert.deepEqual(visibleRanges('2026-12-01', '2026-12-10').map((r) => r.value), [30]);
  assert.deepEqual(visibleRanges('2026-10-01', '2026-12-10').map((r) => r.value), [30, 90]);
  assert.deepEqual(visibleRanges('2026-01-01', '2026-12-10').map((r) => r.value), [30, 90, 365]);
});

test('số ngày vẽ: người mới không có cả tháng ô trống', () => {
  assert.equal(heatSpan(30, null, '2026-12-10'), 14);
  assert.equal(heatSpan(30, '2026-12-10', '2026-12-10'), 14);
  assert.equal(heatSpan(30, '2026-12-01', '2026-12-10'), 14);
  assert.equal(heatSpan(30, '2026-11-20', '2026-12-10'), 21);
  assert.equal(heatSpan(30, '2026-06-01', '2026-12-10'), 30);
  assert.equal(heatSpan(365, '2026-06-01', '2026-12-10'), 193);
});

test('mô tả ô lịch: mức, phút, câu, ngày nghỉ', () => {
  assert.equal(cellAria(cell('2026-12-10', { activity: 2, minutes: 8, answers: 20 })), '10/12 · Học vừa · 8 phút · 20 câu');
  assert.equal(cellAria(cell('2026-12-10', { activity: 1, minutes: 1 })), '10/12 · Học nhẹ · 1 phút');
  assert.equal(cellAria(cell('2026-12-09', { rest: true })), '09/12 · Chưa học · ngày nghỉ của tuần, chuỗi vẫn giữ');
});

test('ba số dưới lịch: đều đặn tính từ ngày học đầu, ngày đầu chưa nêu phần trăm', () => {
  const day1 = { total_days: 1, regular_days: 1, window_days: 1, regularity_percent: null, streak: { current: 1, best: 1 } };
  const [total, regular, streak] = heatStats(day1);
  assert.equal(total.value, '1');
  assert.equal(regular.value, '1/1');
  assert.equal(regular.sub, '1/1 ngày kể từ lần học đầu');
  assert.equal(streak.value, '1');
  const more = heatStats({ total_days: 13, regular_days: 13, window_days: 14, regularity_percent: 93, streak: { current: 11, best: 11 } });
  assert.equal(more[1].value, '93%');
  assert.equal(more[2].sub, 'dài nhất 11 ngày');
  assert.equal(heatStats({ total_days: 0, window_days: 0, regularity_percent: null, streak: { current: 0 } })[1].value, '—');
  assert.deepEqual(heatStats(null), []);
});

test('chi tiết ngày: dòng theo việc đã làm; ngày nghỉ và ngày chưa học', () => {
  assert.equal(kindsText({ words: 3, kanji: 0, grammar: 2 }), '3 từ vựng · 2 mẫu ngữ pháp');
  assert.equal(kindsText({ words: 0, kanji: 0, grammar: 0 }), '');
  assert.deepEqual(dayLines({ studied: false, rest: true })[0], {
    key: 'none',
    title: 'Ngày nghỉ của tuần',
    text: 'Chuỗi và các thành tựu vẫn giữ nguyên.',
  });
  assert.equal(dayLines({ studied: false, rest: false })[0].title, 'Chưa học');
  const lines = dayLines({
    studied: true,
    minutes: 12,
    answers: 30,
    correct: 24,
    sessions: 1,
    learned: { words: 4, kanji: 1, grammar: 0, total: 5 },
    reviewed: { words: 8, kanji: 0, grammar: 0, total: 8 },
    stabilised: { words: 2, kanji: 0, grammar: 0, total: 2 },
    learned_items: [{ item_id: 1, text: '学生' }],
    reviewed_items: [],
    reading: { attempts: 1, correct: 2, total: 3 },
    achievements: [{ title: '10 kiến thức ghi nhớ ổn định', detail: '' }],
  });
  assert.deepEqual(lines.map((l) => l.key), ['time', 'learned', 'reviewed', 'stable', 'reading', 'a-10 kiến thức ghi nhớ ổn định']);
  assert.equal(lines[0].text, '12 phút · 30 câu, nhớ đúng 24 · 1 buổi hoàn thành');
  assert.equal(lines[1].items[0].text, '学生');
  assert.equal(lines[3].title, 'Được củng cố');
  assert.deepEqual(dayLines(null), []);
});

test('bằng chứng trước – sau', () => {
  const v = proofView({ item_id: 7, text: '学生', wrong_day: '2026-12-08', fixed_day: '2026-12-10', correct_since: 3, wrong_total: 2, interval_days: 9, stable: true });
  assert.equal(v.beforeDay, '08/12');
  assert.equal(v.before, 'Chưa nhớ được (sai 2 lần)');
  assert.equal(v.afterDay, '10/12');
  assert.equal(v.after, 'Đã nhớ đúng 3 lượt liền, lịch ôn giãn 9 ngày');
  assert.equal(v.stable, true);
  const same = proofView({ item_id: 8, text: '掛ける', wrong_day: '2026-12-11', fixed_day: '2026-12-11', correct_since: 3, wrong_total: 1, interval_days: 0, stable: false });
  assert.equal(same.after, 'Đã nhớ lại được (3 lượt liền trong ngày)');
  assert.equal(same.note, 'Chờ kiểm chứng khả năng ghi nhớ sau khoảng nghỉ.');
  assert.equal(v.note, '');
  const w = weeklyEvidenceView({ item_id: 1, text: '本', answers_before: 0, first_day: '2026-12-02', correct_now: 5, answers_now: 6, interval_days: 9, solid: true });
  assert.equal(w.before, 'Chưa học');
  assert.equal(w.beforeDay, '02/12');
  assert.equal(w.after, 'Nay nhớ 5/6 lượt, lịch ôn giãn 9 ngày');
});

test('ba bước đầu: hoàn thành thật, thanh tiến độ', () => {
  const none = firstStepsList({ goal_set: true, first_session: false, first_proof: false });
  assert.deepEqual(none.list.map((i) => i.done), [true, false, false]);
  assert.equal(none.done, 1);
  assert.ok(Math.abs(none.ratio - 1 / 3) < 1e-9);
  assert.equal(none.list[0].label, 'Đã đặt mục tiêu');
  assert.equal(firstStepsList({ goal_set: true, first_session: true, first_proof: false }, true).done, 3);
  assert.equal(firstStepsList(null).done, 0);
});

test('cột mốc mới: chỉ thành tựu của hôm nay chưa từng báo', () => {
  const ach = [
    { code: 'solid_10', local_day: '2026-12-10' },
    { code: 'recalled_25', local_day: '2026-12-10' },
    { code: 'comeback:x', local_day: '2026-12-01' },
  ];
  assert.deepEqual(newMilestones(ach, ['recalled_25'], '2026-12-10').map((a) => a.code), ['solid_10']);
  assert.deepEqual(newMilestones(ach, null, '2026-12-09'), []);
  assert.deepEqual(newMilestones(null, [], '2026-12-10'), []);
});

test('chỉ số tuần: hướng tốt theo `better`, đơn vị', () => {
  assert.deepEqual(metricView({ key: 'recall', label: 'Tỷ lệ nhớ', prev: 0.71, cur: 0.84, unit: 'percent', better: 'up' }), {
    key: 'recall',
    label: 'Tỷ lệ nhớ',
    prev: '71%',
    cur: '84%',
    tone: 'up',
  });
  assert.equal(metricView({ prev: 20, cur: 12, unit: 'seconds', better: 'down' }).tone, 'up', 'thời gian trả lời giảm là tốt');
  assert.equal(metricView({ prev: 3, cur: 5, unit: 'days', better: 'down' }).tone, 'down');
  assert.equal(metricView({ prev: 3, cur: 3, unit: 'count', better: 'up' }).tone, 'flat');
  assert.equal(metricView({ prev: null, cur: 3, unit: 'count', better: 'up' }).tone, 'flat');
  assert.equal(metricView({ prev: 100, cur: 200, unit: 'seconds', better: 'up' }).cur, '3 phút');
});

test('khối Coach: nhận định, lời nhắn hôm nay, hay câu “cần thêm”; không có gì thì ẩn', () => {
  const items = { items: [{ id: 1, text: 'Sếp học đều' }, { id: 2, text: '  ' }] };
  assert.equal(coachMode(items, null), 'insights');
  assert.equal(topInsights(items).length, 1);
  // Mỗi loại chỉ giữ nhận định mới nhất: lời khuyên 30 phút cũ không hiện cạnh lời khuyên 20 phút mới.
  const two = { items: [
    { id: 14, kind: 'method', text: '20 phút mỗi ngày' },
    { id: 13, kind: 'method', text: '30 phút mỗi ngày' },
    { id: 15, kind: 'weakness', text: 'Hai mục sai lặp lại' },
  ] };
  assert.deepEqual(topInsights(two).map((i) => i.id), [14, 15]);
  assert.equal(coachMode({ items: [] }, { message: 'Hôm nay em đề xuất…' }), 'brief');
  assert.equal(coachMode(null, { message: null, needs: 'Cần thêm khoảng 30 lượt trả lời' }), 'needs');
  assert.equal(coachMode(null, null), null);
  assert.equal(coachMode({ items: [] }, { message: null, needs: null }), null);
});

test('lượt tự chấm tách khỏi số câu kiểm chứng (Kanji 41 lượt lật, 0/20 câu máy chấm)', () => {
  assert.equal(selfRatedText({ self_rated: 41 }), '41 lượt tự đánh giá (thẻ lật), không tính vào điểm');
  assert.equal(selfRatedText({}), '');
});
