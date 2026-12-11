import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  actionLabel,
  briefHero,
  changeSummary,
  coachStats,
  formatMetric,
  hasUnseen,
  heroDateLine,
  heroEvidence,
  heroLayers,
  insightEvent,
  insightKind,
  memorySections,
  metricChange,
  mixSegments,
  mixSpeech,
  orbState,
  previousOf,
  proposalStatusLabel,
  runningCoachJobs,
  splitProposals,
  verdictLine,
  weekLabel,
} from './coach-state.js';

const job = (kind, status, error = null) => ({ id: 1, kind, status, error });
const jobs = (...recent) => ({ counts: {}, recent });
const ready = { state: 'ready', message: 'Chào sếp' };

test('orb: chỉ việc Coach đang chạy mới là “analyzing”', () => {
  assert.equal(orbState(ready, jobs(job('coach_session', 'running')), null, null), 'analyzing');
  assert.equal(orbState(ready, jobs(job('coach_weekly', 'running')), null, null), 'analyzing');
  assert.equal(orbState(ready, jobs(job('coach_goal', 'running')), null, null), 'analyzing');
  // Việc soạn nội dung (không phải Coach) không làm quả cầu «nghĩ».
  assert.equal(orbState(ready, jobs(job('word_enrich', 'running')), null, null), 'ready');
  assert.equal(orbState(ready, jobs(job('reading_passage', 'running')), null, null), 'ready');
});

test('orb: brief “analyzing” mà không có việc Coach nào thì không animate', () => {
  const b = { state: 'analyzing', message: null };
  assert.equal(orbState(b, jobs(), null, null), 'idle');
  assert.equal(orbState(b, null, null, null), 'idle');
  assert.equal(orbState(b, jobs(job('word_enrich', 'running')), null, null), 'idle');
  // Việc Coach xếp hàng + brief analyzing thì mới tính.
  assert.equal(orbState(b, jobs(job('coach_session', 'pending')), null, null), 'analyzing');
  // Việc chờ có lỗi không tính.
  assert.equal(orbState(b, jobs(job('coach_session', 'pending', 'hết giờ')), null, null), 'idle');
});

test('orb: việc Coach chỉ chờ khi brief ready thì không phải analyzing', () => {
  assert.equal(orbState(ready, jobs(job('coach_session', 'pending')), null, null), 'ready');
});

test('orb: offline, needs_data theo brief', () => {
  assert.equal(orbState({ state: 'offline' }, jobs(), null, null), 'offline');
  assert.equal(orbState({ state: 'offline' }, jobs(job('coach_session', 'pending')), { items: [{ unseen: true }] }, null), 'offline');
  assert.equal(orbState({ state: 'needs_data' }, jobs(), null, null), 'needs_data');
  // Việc đang chạy thật nghĩa là còn kết nối.
  assert.equal(orbState({ state: 'offline' }, jobs(job('coach_session', 'running')), null, null), 'analyzing');
});

test('orb: “new” khi có nhận định chưa xem hoặc đề xuất chờ duyệt', () => {
  assert.equal(orbState(ready, jobs(), { items: [{ unseen: false }, { unseen: true }] }, null), 'new');
  assert.equal(orbState(ready, jobs(), { items: [] }, { pending: [{ id: 1 }], history: [] }), 'new');
  assert.equal(orbState(ready, jobs(), { items: [{ unseen: false }] }, { pending: [], history: [] }), 'ready');
  assert.equal(orbState(null, jobs(), { items: [{ unseen: true }] }, null), 'new');
});

test('orb: thiếu mọi thứ thì idle; brief idle giữ idle', () => {
  assert.equal(orbState(null, null, null, null), 'idle');
  assert.equal(orbState(undefined, undefined, undefined, undefined), 'idle');
  assert.equal(orbState({ state: 'idle' }, jobs(), null, null), 'idle');
});

test('runningCoachJobs: chỉ loại Coach, chỉ running', () => {
  const j = jobs(job('coach_session', 'running'), job('coach_session', 'pending'), job('word_enrich', 'running'));
  assert.equal(runningCoachJobs(j).length, 1);
  assert.equal(runningCoachJobs(null).length, 0);
});

test('briefHero: có lời (rule hoặc AI) và không thiếu dữ liệu thì làm hero, kể cả khi ngoại tuyến', () => {
  assert.ok(briefHero({ state: 'ready', message: 'Xin chào', source: 'ai' }));
  assert.ok(briefHero({ state: 'ready', message: 'Xin chào', source: 'rule' }));
  assert.equal(briefHero({ state: 'ready', message: '  ' }), null);
  assert.equal(briefHero({ state: 'ready', message: null }), null);
  assert.equal(briefHero({ state: 'needs_data', message: 'x' }), null);
  assert.ok(briefHero({ state: 'offline', message: 'x', source: 'rule' }));
  assert.ok(briefHero({ state: 'analyzing', message: 'x', source: 'rule' }));
  assert.equal(briefHero({ state: 'analyzing', message: null }), null);
  assert.equal(briefHero({ state: 'idle', message: 'x' }), null);
  assert.equal(briefHero(null), null);
});

test('actionLabel: thêm số phút khi nhãn chưa có', () => {
  assert.equal(actionLabel({ label: 'Bắt đầu cùng Coach', minutes: 5 }), 'Bắt đầu cùng Coach · 5 phút');
  assert.equal(actionLabel({ label: 'Học 5 phút', minutes: 5 }), 'Học 5 phút');
  assert.equal(actionLabel({ label: 'Bắt đầu', minutes: null }), 'Bắt đầu');
  assert.equal(actionLabel(null), '');
});

test('verdict và trạng thái đề xuất bằng tiếng Việt', () => {
  assert.equal(verdictLine('worked'), 'Đề xuất trước: hiệu quả');
  assert.equal(verdictLine('mixed'), 'Đề xuất trước: chưa rõ');
  assert.equal(verdictLine('no_effect'), 'Đề xuất trước: chưa hiệu quả');
  assert.equal(verdictLine('too_early'), 'Đề xuất trước: còn sớm để đánh giá');
  assert.equal(verdictLine('la'), '');
  assert.equal(proposalStatusLabel('accepted'), 'Đang áp dụng');
  assert.equal(proposalStatusLabel('rejected'), 'Đã giữ nguyên');
});

test('mixSegments chuẩn hoá về 100 và giữ thứ tự từ vựng, kanji, ngữ pháp', () => {
  const s = mixSegments({ words: 60, kanji: 20, grammar: 20 });
  assert.deepEqual(s.map((x) => x.label), ['Từ vựng', 'Kanji', 'Ngữ pháp']);
  assert.deepEqual(s.map((x) => Math.round(x.pct)), [60, 20, 20]);
  const odd = mixSegments({ words: 3, kanji: 1, grammar: 0 });
  assert.equal(odd.reduce((a, x) => a + x.pct, 0), 100);
  assert.deepEqual(mixSegments(null).map((x) => x.pct), [0, 0, 0]);
  assert.equal(mixSpeech({ words: 40, kanji: 20, grammar: 40 }), 'Từ vựng 40%, Kanji 20%, Ngữ pháp 40%');
});

test('splitProposals chịu dữ liệu thiếu', () => {
  assert.deepEqual(splitProposals(null), { pending: [], history: [] });
  assert.equal(splitProposals({ pending: [{ id: 1 }] }).pending.length, 1);
});

test('định dạng chỉ số tuần theo đơn vị', () => {
  assert.equal(formatMetric(0.84, 'percent'), '84%');
  assert.equal(formatMetric(84, 'percent'), '84%');
  assert.equal(formatMetric(95, 'seconds'), '1 phút 35 giây');
  assert.equal(formatMetric(8, 'seconds'), '8 giây');
  assert.equal(formatMetric(5, 'days'), '5 ngày');
  assert.equal(formatMetric(1240, 'count'), (1240).toLocaleString('vi-VN'));
  assert.equal(formatMetric(null, 'count'), '—');
});

test('metricChange: tốt hay xấu theo `better`', () => {
  const up = metricChange({ prev: 0.71, cur: 0.84, unit: 'percent', better: 'up' });
  assert.equal(up.tone, 'good');
  assert.equal(up.text, '▲ 13 điểm %');
  // Thời gian trả lời giảm là tốt.
  const faster = metricChange({ prev: 9, cur: 6, unit: 'seconds', better: 'down' });
  assert.equal(faster.tone, 'good');
  assert.equal(faster.text, '▼ 3 giây');
  assert.equal(metricChange({ prev: 3, cur: 5, unit: 'days', better: 'down' }).tone, 'bad');
  assert.equal(metricChange({ prev: 4, cur: 4, unit: 'count', better: 'up' }).tone, 'flat');
  assert.deepEqual(metricChange({ prev: null, cur: 4, unit: 'count', better: 'up' }), { tone: 'flat', text: '' });
});

test('weekLabel', () => {
  assert.equal(weekLabel('2026-12-07'), 'Tuần từ 07/12');
  assert.equal(weekLabel('x'), '');
});

test('nhãn nhận định', () => {
  assert.equal(insightKind('weakness'), 'Cần chú ý');
  assert.equal(insightKind('xx'), 'Nhận định');
  assert.equal(insightEvent('weekly'), 'tổng kết tuần');
  assert.equal(insightEvent('xx'), '');
  assert.equal(hasUnseen({ items: [{ unseen: false }, { unseen: true }] }), true);
  assert.equal(hasUnseen({ items: [] }), false);
  assert.equal(hasUnseen(null), false);
});

test('memorySections bỏ nhóm rỗng, giữ thứ tự', () => {
  const p = {
    strengths: [{ text: 'a', evidence: 'x' }],
    weaknesses: [],
    habits: [{ text: 'b', evidence: 'y' }],
    methods_worked: [],
    methods_not_worked: [{ text: 'c', evidence: 'z' }],
  };
  assert.deepEqual(memorySections(p).map((g) => g.key), ['strengths', 'habits', 'methods_not_worked']);
  assert.deepEqual(memorySections(null), []);
});

test('coachStats: chỉ số thật, bỏ chỉ số không có dữ liệu', () => {
  const brief = { action: { minutes: 5 } };
  const memory = { profile: { weaknesses: [{ text: 'a' }, { text: 'b' }] } };
  const roadmap = { roadmap: { milestone: { days: 12, words: 40, grammar: 6, kanji: 14 } } };
  const all = coachStats(brief, memory, roadmap);
  assert.deepEqual(all.map((s) => [s.key, s.value]), [['weak', '2'], ['minutes', '5'], ['milestone', '60']]);
  assert.equal(all[2].sub, 'trong 12 ngày');
  assert.deepEqual(coachStats(null, null, null), []);
  assert.deepEqual(coachStats(brief, { profile: { weaknesses: [] } }, { roadmap: null }).map((s) => s.key), ['minutes']);
  assert.deepEqual(coachStats({ action: null }, { profile: null }, null), []);
});

test('changeSummary: chỉ liệt kê phần đổi', () => {
  const mix = { type: 'mix', current: { words: 60, kanji: 20, grammar: 20 }, proposed: { words: 40, kanji: 20, grammar: 40 } };
  assert.equal(changeSummary(mix), 'Từ vựng 60% → 40%, Ngữ pháp 20% → 40%');
  assert.equal(changeSummary({ type: 'method', text: 'Tăng bài gõ kana' }), 'Tăng bài gõ kana');
  assert.equal(changeSummary(null), '');
});

test('heroEvidence: bỏ chip ngày dùng khi đã có «Ngày N», tối đa 3 chip', () => {
  const ev = ['Ngày dùng Lingora', 'Thẻ đến hạn', 'Thẻ lấp lỗ hổng', 'Bài mới', 'Buổi gần nhất'].map((label) => ({ label, value: '1' }));
  assert.deepEqual(heroEvidence({ day_number: 2, evidence: ev }).map((e) => e.label), ['Thẻ đến hạn', 'Thẻ lấp lỗ hổng', 'Bài mới']);
  assert.deepEqual(heroEvidence({ day_number: null, evidence: ev.slice(0, 2) }).map((e) => e.label), ['Ngày dùng Lingora', 'Thẻ đến hạn']);
  assert.deepEqual(heroEvidence({ evidence: null }), []);
  assert.deepEqual(heroEvidence(null), []);
});

const layered = (insight, strategy, live) => ({
  state: 'ready',
  layers: {
    insight: insight && { text: insight[0], source: insight[1] },
    strategy: strategy && { text: strategy[0], source: strategy[1] },
    live: live && { text: live, source: 'code' },
  },
});

test('heroLayers: ba lớp theo thứ tự, một nhãn AI ở lớp AI cuối, lớp số liệu không bao giờ là AI', () => {
  const b = layered(['Hôm qua sếp đã bắt đầu.', 'ai'], ['Lịch ôn nhẹ, mình học mới.', 'ai'], 'Còn 4 thẻ mới. Mình bắt đầu bằng 5 phút nhé.');
  assert.deepEqual(
    heroLayers(b).map((l) => [l.key, l.ai, l.badge]),
    [
      ['insight', true, false],
      ['strategy', true, true],
      ['live', false, false],
    ],
  );
  // Nhận định của AI còn đúng, chiến lược đã về lời do code soạn: nhãn nằm ở nhận định.
  const mixed = layered(['Hôm qua sếp đã bắt đầu.', 'ai'], ['Ôn trước rồi học mới.', 'rule'], 'Còn 2 thẻ.');
  assert.deepEqual(heroLayers(mixed).map((l) => l.badge), [true, false, false]);
  // Lời do code soạn: không nhãn; lớp rỗng bị bỏ.
  const rule = layered(null, ['Ôn trước rồi học mới.', 'rule'], '  ');
  assert.deepEqual(heroLayers(rule).map((l) => [l.key, l.badge]), [['strategy', false]]);
  // Máy chủ cũ: một đoạn message.
  assert.deepEqual(heroLayers({ message: ' Xin chào ', source: 'ai' }), [{ key: 'message', text: 'Xin chào', ai: true, badge: true }]);
  assert.deepEqual(heroLayers(null), []);
});

test('briefHero: thẻ ba lớp làm hero khi có ít nhất một lớp có chữ', () => {
  assert.ok(briefHero(layered(null, null, 'Còn 4 thẻ mới.')));
  assert.equal(briefHero(layered(null, null, null)), null);
  assert.equal(briefHero({ ...layered(['x', 'ai'], null, null), state: 'needs_data' }), null);
});

test('heroDateLine: ngày, «Ngày N» và vòng đời người học', () => {
  const b = { day_number: 2, learner: { lifecycle: 'starting', lifecycle_label: 'Mới bắt đầu' } };
  assert.equal(heroDateLine('Thứ Sáu, 11/12', b), 'Thứ Sáu, 11/12 · Ngày 2 · Mới bắt đầu');
  assert.equal(heroDateLine('Thứ Sáu, 11/12', { day_number: null }), 'Thứ Sáu, 11/12');
  assert.equal(heroDateLine('Thứ Sáu, 11/12', null), 'Thứ Sáu, 11/12');
});

test('previousOf: nhận xét sau buổi trước khi hôm nay chưa có lời AI', () => {
  const p = previousOf({ previous: { when: 'hôm qua', title: 'T', text: ' Buổi trước sếp còn sai 以上. ', source: 'ai' } });
  assert.deepEqual(p, { when: 'hôm qua', title: 'T', text: 'Buổi trước sếp còn sai 以上.', ai: true });
  assert.equal(previousOf({ previous: { text: 'x' } }).when, 'buổi trước');
  assert.equal(previousOf({ previous: null }), null);
  assert.equal(previousOf({ previous: { text: '  ' } }), null);
  assert.equal(previousOf(null), null);
});
