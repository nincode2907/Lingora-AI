import test from 'node:test';
import assert from 'node:assert/strict';
import { splitPattern,
  tileText,
  fold,
  matchesQuery,
  countsFor,
  translateLabel,
  translateButton,
  progressLine, offTargetNote, patternName, patternParts } from './grammar-view.js';

const subject = { pattern: '〜が（subject）', label_en: 'subject', meaning_en: 'subject marker' };

test('chỉ tách ghi chú khi máy chủ báo là ghi chú tiếng Anh', () => {
  assert.deepEqual(splitPattern(subject), { main: '〜が', note: 'subject' });
  assert.deepEqual(splitPattern({ pattern: '〜場合（は）', label_en: null }), { main: '〜場合（は）', note: '' });
  assert.deepEqual(splitPattern({ pattern: '〜から' }), { main: '〜から', note: '' });
  assert.deepEqual(splitPattern(null), { main: '', note: '' });
});

test('hiện tiếng Việt khi có, tiếng Anh kèm cờ EN khi chưa dịch', () => {
  assert.deepEqual(tileText(subject), {
    main: '〜が',
    label: 'subject',
    labelEn: true,
    meaning: 'subject marker',
    meaningEn: true,
  });
  const vi = { ...subject, meaning_vi: 'trợ từ chủ ngữ', label_vi: 'chủ ngữ' };
  assert.deepEqual(tileText(vi), {
    main: '〜が',
    label: 'chủ ngữ',
    labelEn: false,
    meaning: 'trợ từ chủ ngữ',
    meaningEn: false,
  });
  // Nghĩa đã dịch nhưng ghi chú chưa: từng phần quyết định riêng.
  const half = { ...subject, meaning_vi: 'trợ từ chủ ngữ' };
  assert.equal(tileText(half).meaningEn, false);
  assert.equal(tileText(half).labelEn, true);
  assert.equal(tileText({ pattern: '〜から' }).meaning, '');
});

test('tìm không phân biệt dấu, theo cả nghĩa tiếng Việt và tiếng Anh', () => {
  const g = { ...subject, meaning_vi: 'vì, bởi vì', label_vi: 'chủ ngữ' };
  assert.equal(fold('Đường'), 'duong');
  for (const q of ['bởi', 'boi', 'chu ngu', 'subject', 'marker', '〜が']) {
    assert.ok(matchesQuery(g, fold(q)), q);
  }
  assert.ok(!matchesQuery(g, fold('because')));
  assert.ok(matchesQuery(g, ''));
  assert.ok(matchesQuery({ pattern: 'は' }, fold('は')));
});

const translation = {
  all: { total: 5, translated: 1, pending: 4, in_flight: 2, failed: 0 },
  levels: [
    { level: 5, total: 3, translated: 1, pending: 2, in_flight: 2, failed: 0 },
    { level: 4, total: 2, translated: 0, pending: 2, in_flight: 0, failed: 1 },
  ],
};

test('số liệu theo bộ lọc', () => {
  assert.equal(countsFor(translation, 0).total, 5);
  assert.equal(countsFor(translation, 4).failed, 1);
  assert.equal(countsFor(translation, 3).total, 0);
  assert.equal(countsFor(null, 5).pending, 0);
});

test('nút Dịch: nhãn theo cấp, ẩn khi hết, tắt khi đã xếp hết', () => {
  assert.equal(translateLabel(5), 'Dịch N5 sang tiếng Việt');
  assert.equal(translateLabel(0), 'Dịch tất cả');
  assert.deepEqual(translateButton(4, countsFor(translation, 4)), {
    hidden: false,
    disabled: false,
    label: 'Dịch N4 sang tiếng Việt',
  });
  assert.deepEqual(translateButton(5, countsFor(translation, 5)), {
    hidden: false,
    disabled: true,
    label: 'Đang dịch…',
  });
  assert.equal(translateButton(5, countsFor(translation, 5), false, false).label, 'Đã xếp vào hàng đợi');
  assert.equal(translateButton(0, countsFor(translation, 0), true).disabled, true);
  assert.equal(translateButton(0, { pending: 0 }).hidden, true);
  assert.equal(translateButton(0, null).hidden, true);
});

test('dòng tiến độ: đang dịch, chờ Coach kết nối, lỗi, xong', () => {
  const n5 = countsFor(translation, 5);
  assert.deepEqual(progressLine(n5, true), {
    kind: 'translating',
    text: 'Đang dịch 2 mẫu…',
    done: 'Đã dịch 1/3 mẫu',
  });
  const off = progressLine(n5, false);
  assert.equal(off.kind, 'queued');
  assert.match(off.text, /sẽ dịch khi Lingora Coach kết nối/);
  assert.equal(progressLine(countsFor(translation, 4), true).kind, 'failed');
  assert.deepEqual(progressLine({ total: 3, translated: 3, pending: 0, in_flight: 0, failed: 0 }, true), {
    kind: 'done',
    text: '',
    done: 'Đã dịch 3/3 mẫu',
  });
  assert.equal(progressLine({ total: 3, translated: 0, pending: 3, in_flight: 0, failed: 0 }, true).kind, 'partial');
  assert.equal(progressLine(null, true).kind, 'empty');
});

test('gom cách dùng cùng mẫu lõi và chia theo nhóm chức năng', async () => {
  const { clusterByCore, groupSections, groupingLine } = await import('./grammar-view.js');
  const items = [
    { id: 1, pattern: '〜に（destination）', core: 'に', groups: ['particle'] },
    { id: 2, pattern: '〜で', core: 'で', groups: ['particle'] },
    { id: 3, pattern: '〜に（time）', core: 'に', groups: ['particle', 'time_order'] },
    { id: 4, pattern: '〜たら', core: 'たら', groups: [] },
  ];
  const cl = clusterByCore(items);
  assert.deepEqual(cl.map((c) => [c.core, c.items.map((i) => i.id)]), [['に', [1, 3]], ['で', [2]], ['たら', [4]]]);
  const secs = groupSections(items, [
    { id: 'particle', label: 'Trợ từ' },
    { id: 'condition', label: 'Điều kiện' },
    { id: 'time_order', label: 'Thời gian' },
  ]);
  assert.deepEqual(secs.map((s) => [s.key, s.items.length]), [['particle', 3], ['time_order', 1], ['', 1]]);
  assert.equal(groupingLine({ total: 4, tagged: 3, pending: 1, in_flight: 0, failed: 0 }, true).canTag, true);
  assert.equal(groupingLine({ total: 4, tagged: 3, pending: 1, in_flight: 1, failed: 0 }, true).canTag, false);
  assert.match(groupingLine({ total: 4, tagged: 3, pending: 1, in_flight: 1, failed: 0 }, false).text, /chờ/);
  assert.equal(groupingLine(null, true).text, '');
});

test('offTargetNote: câu đúng mà lệch mẫu thì nói rõ, không coi là đã nhớ mẫu', () => {
  const n = offTargetNote({ correct: true, offTarget: true, expected: 'に / へ', given: 'へ' });
  assert.equal(n.title, 'Câu của sếp đúng!');
  assert.match(n.text, /đang luyện “に”/);
  assert.match(n.text, /Sếp dùng “へ”/);
  assert.equal(offTargetNote({ correct: true, offTarget: false }), null);
  assert.equal(offTargetNote({ correct: false, offTarget: true }), null);
  assert.equal(offTargetNote(null), null);
});

test('tên mẫu: thay ghi chú tiếng Anh bằng tiếng Việt, chưa dịch thì bỏ', () => {
  assert.equal(patternName('〜に（indirect object）', { value: 'đối tượng gián tiếp' }), '〜に（đối tượng gián tiếp）');
  assert.equal(patternName('〜に（indirect object）', 'người nhận'), '〜に（người nhận）');
  assert.equal(patternName('〜に（indirect object）'), '〜に');
  assert.equal(patternName('〜場合（は）', 'x'), '〜場合（は）');
  assert.equal(patternName('〜は'), '〜は');
  assert.deepEqual(patternParts('〜に（đối tượng gián tiếp）'), { main: '〜に', note: 'đối tượng gián tiếp' });
});
