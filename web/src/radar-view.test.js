import test from 'node:test';
import assert from 'node:assert/strict';
import { etaChange, exploreLine, itemHref, radarSections, vnDate } from './radar-view.js';

test('ngày dự kiến chỉ hiện khi sớm hơn thật', () => {
  assert.equal(vnDate('2027-12-23'), '23/12/2027');
  assert.equal(vnDate(''), '');
  assert.deepEqual(etaChange({ eta_before: '2027-12-23', eta_after: '2027-12-15', days_saved: 8 }), {
    before: '23/12/2027',
    after: '15/12/2027',
    days: 8,
  });
  assert.equal(etaChange({ eta_before: '2027-12-23', eta_after: '2027-12-23', days_saved: null }), null);
  assert.equal(etaChange(null), null);
});

test('bảng Radar bỏ nhóm rỗng, giữ thứ tự xác nhận → chờ → lời kể', () => {
  const s = radarSections({ confirmed: [{ item_id: 1 }], pending: [], claims: [{ item_id: 2 }], reopened: [{ item_id: 3 }] });
  assert.deepEqual(s.map((x) => x.key), ['confirmed', 'claims', 'reopened']);
  assert.deepEqual(radarSections(null), []);
});

test('dòng thăm dò và đường dẫn mục', () => {
  assert.match(exploreLine({ answered: 0 }), /Chưa có câu thăm dò/);
  assert.equal(exploreLine({ window_days: 14, answered: 5, correct: 4 }), '14 ngày qua: 4/5 câu thăm dò đúng.');
  assert.equal(itemHref({ kind: 'grammar', item_id: 7 }), '#/grammar/7');
  assert.equal(itemHref({ kind: 'word', item_id: 7 }), null);
});
