import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  chapterEyebrow,
  chapterTotals,
  coachLine,
  currentNode,
  dayRange,
  daysLabel,
  doneFraction,
  expandedChapters,
  findNode,
  ghostPath,
  labelSide,
  monthRange,
  nodeCounts,
  nodeGlyph,
  doneTone,
  nodeXs,
  pathD,
  scopeCoverage,
  scopeLevels,
  simVerdict,
  strategyCard,
  unitsStatus,
} from './path-view.js';

test('đường uốn: vị trí lặp theo chu kỳ, luôn trong khung, đường nối đủ đoạn', () => {
  const xs = nodeXs(10);
  assert.equal(xs.length, 10);
  assert.equal(xs[0], 50);
  assert.equal(xs[2], 76);
  assert.equal(xs[6], 24);
  assert.ok(xs.every((x) => x >= 10 && x <= 90));
  const d = pathD(xs.slice(0, 3), 100);
  assert.equal(d.split('C').length - 1, 2);
  assert.ok(d.startsWith('M50,50 '));
  assert.equal(pathD([50], 100), '');
});

test('nhãn nằm phía đối diện nút', () => {
  assert.equal(labelSide(24), 'right');
  assert.equal(labelSide(50), 'right');
  assert.equal(labelSide(76), 'left');
});

test('phần đường đã đi tới nút hiện tại', () => {
  const nodes = (s) => s.map((status) => ({ status }));
  assert.equal(doneFraction(nodes(['done', 'done', 'current', 'upcoming', 'upcoming'])), 0.5);
  assert.equal(doneFraction(nodes(['current', 'upcoming'])), 0);
  assert.equal(doneFraction(nodes(['done', 'done'])), 1);
  assert.equal(doneFraction(nodes(['upcoming', 'upcoming'])), 0);
  assert.equal(doneFraction(nodes(['done'])), 0);
});

test('khoảng tháng và khoảng ngày', () => {
  assert.equal(monthRange('2027-03-05', '2027-07-30'), 'Tháng 03 – 07/2027');
  assert.equal(monthRange('2026-12-10', '2027-03-01'), 'Tháng 12/2026 – 03/2027');
  assert.equal(monthRange('2027-03-05', '2027-03-30'), 'Tháng 03/2027');
  assert.equal(monthRange('2027-03-05', null), 'Tháng 03/2027');
  assert.equal(monthRange(null, null), '');
  assert.equal(dayRange('2026-12-13', '2026-12-16'), '13/12 – 16/12');
  assert.equal(dayRange('2026-12-13', '2026-12-13'), '13/12');
  assert.equal(dayRange(null, null), '');
});

test('nhãn chương, chữ trong nút, số mục', () => {
  assert.equal(chapterEyebrow({ index: 1, level: 5 }), 'CHƯƠNG 01 · N5');
  assert.equal(nodeGlyph({ kind: 'grammar' }), '文');
  assert.equal(nodeGlyph({ kind: 'kanji' }), '漢');
  assert.equal(nodeGlyph({ kind: 'lạ' }), '学');
  assert.equal(nodeCounts({ words: 19, grammar: 9, kanji: 11 }), '19 từ · 9 mẫu · 11 chữ Hán');
  assert.equal(nodeCounts({ words: 0, grammar: 3, kanji: 0 }), '3 mẫu');
  assert.deepEqual(chapterTotals({ words_total: 5, words_done: 1, grammar_total: 2, grammar_done: 2, kanji_total: 3, kanji_done: 0 }), { total: 10, done: 3 });
});

const PATH = {
  current_chapter: 1,
  current_node: 'c4-2',
  chapters: [
    { level: 5, nodes: [{ id: 'c5-1', status: 'done' }] },
    { level: 4, nodes: [{ id: 'c4-1', status: 'done' }, { id: 'c4-2', status: 'current' }] },
    { level: 3, nodes: [{ id: 'c3-1', status: 'upcoming' }] },
  ],
};

test('tìm nút và chương mở sẵn: chỉ chương đang ở, người dùng bật tắt được', () => {
  assert.equal(findNode(PATH, 'c3-1').chapter.level, 3);
  assert.equal(findNode(PATH, 'x'), null);
  assert.equal(currentNode(PATH).node.id, 'c4-2');
  assert.equal(currentNode({ chapters: [] }), null);
  assert.deepEqual(expandedChapters(PATH), { 5: false, 4: true, 3: false });
  assert.deepEqual(expandedChapters(PATH, { 3: true, 4: false }), { 5: false, 4: false, 3: true });
});

test('số ngày thành chữ', () => {
  assert.equal(daysLabel(12), '12 ngày');
  assert.equal(daysLabel(140), '140 ngày (~5 tháng)');
  assert.equal(daysLabel(866), '866 ngày (~2 năm 4 tháng)');
  assert.equal(daysLabel(730), '730 ngày (~2 năm)');
});

test('kết quả so với ngày thi: sớm, chậm, vừa kịp, chưa ước được', () => {
  assert.deepEqual(simVerdict({ date: '2027-11-18', slack_days: 18 }), { tone: 'early', text: 'Dự kiến sớm 18 ngày' });
  assert.deepEqual(simVerdict({ date: '2028-04-23', slack_days: -139 }), { tone: 'late', text: 'Dự kiến chậm 139 ngày (~5 tháng)' });
  assert.equal(simVerdict({ date: '2027-12-06', slack_days: 0 }).text, 'Vừa kịp ngày thi');
  assert.equal(simVerdict({ date: '2027-12-06', slack_days: null }).tone, 'none');
  assert.equal(simVerdict({ date: null, slack_days: null }).tone, 'none');
});

test('lời Coach theo trạng thái: tự xưng em, gọi sếp', () => {
  const cur = { status: 'current', total: 40, start: '2026-12-10', end: '2026-12-12' };
  assert.match(coachLine(cur), /^Em chia phần này vừa sức: 40 mục trong khoảng 3 ngày/);
  assert.match(coachLine({ status: 'current', total: 40 }, 10), /trong khoảng 4 ngày/);
  assert.match(coachLine({ status: 'done' }), /sếp xong rồi/);
  assert.match(coachLine({ status: 'upcoming' }), /Chưa tới lượt/);
  assert.match(coachLine({ star: true, status: 'upcoming' }), /cột mốc/);
  assert.equal(coachLine(null), '');
  for (const n of [cur, { status: 'done' }, { status: 'upcoming' }, { star: true }]) assert.doesNotMatch(coachLine(n), /bạn/i);
});

test('phạm vi mục tiêu quyết định các cấp hiện ra', () => {
  assert.deepEqual(scopeLevels({ target_level: 2 }), [5, 4, 3, 2]);
  assert.deepEqual(scopeLevels({ target_level: null, self_level: 5 }), [5, 4]);
  assert.deepEqual(scopeLevels({ target_level: null, self_level: null }), [5]);
  assert.deepEqual(scopeLevels(null), [5]);
  const cov = [1, 2, 3, 4, 5].map((level) => ({ level }));
  assert.deepEqual(scopeCoverage(cov, { target_level: 2 }).map((c) => c.level), [2, 3, 4, 5]);
});

test('đường mờ: cùng hình dạng với đường thật, nút xám, chương đầu đang ở', () => {
  const p = ghostPath({ target_level: 3 });
  assert.deepEqual(p.chapters.map((c) => c.level), [5, 4, 3]);
  assert.equal(p.chapters[0].status, 'current');
  assert.equal(p.chapters[2].title, 'Chinh phục N3');
  assert.equal(p.chapters[0].nodes.length, 5);
  assert.ok(p.chapters[0].nodes.every((n) => n.status === 'upcoming'));
  assert.equal(p.chapters[0].nodes[4].star, true);
  assert.equal(ghostPath(null).chapters.length, 3);
});

test('Unit: bốn trạng thái và lời Coach khi học hết nhưng chưa vững', async () => {
  const { unitStateRows, coachLine, UNIT_PHASE_LABELS } = await import('./path-view.js');
  const unit = {
    seq: 3,
    title: 'Một ngày của sếp',
    can_do: 'Sếp có thể đọc câu đơn giản về sinh hoạt hằng ngày.',
    why: 'Các từ dùng cùng nhau.',
    states: { total: 36, learned: 36, consolidating: 18, solid: 18, applied: 12 },
    phase: 'consolidating',
  };
  const rows = unitStateRows(unit);
  assert.deepEqual(
    rows.map((r) => [r.key, r.n]),
    [
      ['learned', 36],
      ['consolidating', 18],
      ['solid', 18],
      ['applied', 12],
    ],
  );
  assert.deepEqual(unitStateRows(null), []);
  const line = coachLine({ status: 'done', total: 36, unit });
  assert.match(line, /Còn 18 mục chưa vững/);
  assert.match(line, /không cần dừng lại/);
  assert.match(coachLine({ status: 'done', total: 36, unit: { ...unit, phase: 'solid' } }), /đã vững/);
  assert.equal(UNIT_PHASE_LABELS.consolidating, 'Đã học hết, đang củng cố');
});

test('thẻ chiến lược: muộn hơn ngày thi, dữ liệu ban đầu thì không khuyên đổi lớn', () => {
  const base = {
    goal: { kind: 'jlpt', target_level: 2, exam_date: '2027-12-06' },
    eta: { date: '2029-08-19' },
    confidence: { level: 'initial', label: 'Dữ liệu ban đầu' },
  };
  const c = strategyCard(base);
  assert.equal(c.title, 'Chiến lược JLPT N2');
  assert.equal(c.tone, 'late');
  assert.match(c.gap, /^Muộn 622 ngày/);
  assert.match(c.remark, /có thêm dữ liệu/);
  assert.equal(c.confidence, 'Dữ liệu ban đầu');

  const at = (study_days) => strategyCard({ ...base, confidence: { level: 'initial', study_days } }).remark;
  assert.match(at(0), /chưa học buổi nào/);
  assert.match(at(5), /mới học được 5 ngày/);
  const p = strategyCard({ ...base, confidence: { level: 'personal', label: 'Dự báo cá nhân hoá' } });
  assert.doesNotMatch(p.remark, /có thêm dữ liệu/);

  const ok = strategyCard({ ...base, eta: { date: '2027-10-01' } });
  assert.equal(ok.tone, 'early');
  assert.match(ok.gap, /^Sớm/);
  assert.match(ok.remark, /giữ nhịp/);

  const none = strategyCard({ ...base, eta: { date: null } });
  assert.equal(none.tone, 'none');
  assert.equal(strategyCard({ goal: { kind: 'jlpt', target_level: 2 }, eta: {} }), null);
});

test('trạng thái Unit: lộ trình cơ bản, đang tổ chức, đã có Unit, lỗi thì về cơ bản', () => {
  assert.equal(unitsStatus({ units_status: 'basic' }).label, 'Lộ trình cơ bản');
  assert.equal(unitsStatus({ units_status: 'organizing' }).label, 'Coach đang tổ chức bài học sắp tới');
  assert.equal(unitsStatus({ units_status: 'ready' }).label, 'Unit do Coach nhóm');
  assert.equal(unitsStatus({ units_status: 'failed' }).label, 'Lộ trình cơ bản');
  assert.match(unitsStatus({ units_status: 'failed' }).text, /chưa thành/);
  assert.equal(unitsStatus({}), null);
});

test('nút Unit lấy chữ Hán theo nội dung; nút đã xong tách đã vững và đã học hết', () => {
  assert.equal(nodeGlyph({ kind: 'mixed', unit: { seq: 1 }, samples: ['アパート', '〜に（tần suất）', '長'] }), '長');
  assert.equal(nodeGlyph({ kind: 'grammar', samples: ['本'] }), '文');
  assert.equal(nodeGlyph({ kind: 'mixed', unit: { seq: 2 }, samples: ['〜へ'] }), '学');
  assert.equal(doneTone({ unit: { phase: 'solid' } }), 'solid');
  assert.equal(doneTone({ unit: { phase: 'consolidating' } }), 'learned');
  assert.equal(doneTone({}), 'learned');
});
