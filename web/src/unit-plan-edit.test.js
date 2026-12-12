import { test } from 'node:test';
import assert from 'node:assert/strict';
import { objectiveEdit, relationLabel, removeAnchorEdit, removeRelationEdit } from './unit-plan-edit.js';

const plan = {
  anchors: [
    { key: 'a1', ja: '本を見る。', kana: 'ほんをみる。', vi: 'Xem sách.', uses: [1, 2], focus: [], ai_filled: true },
    { key: 'a2', ja: '友達に見せる。', kana: 'ともだちにみせる。', vi: 'Cho bạn bè xem.', uses: [3], ai_filled: false },
  ],
};

test('gỡ câu ví dụ gửi lại các câu còn lại đúng khuôn sửa tay (không kèm ai_filled)', () => {
  assert.deepEqual(removeAnchorEdit(plan, 'a1'), {
    anchors: [{ key: 'a2', ja: '友達に見せる。', kana: 'ともだちにみせる。', vi: 'Cho bạn bè xem.', uses: [3], focus: [] }],
  });
  assert.deepEqual(removeAnchorEdit(null, 'a1'), { anchors: [] });
});

test('mục tiêu rỗng không gửi; quan hệ gỡ theo bộ ba và hiện bằng chữ của mục', () => {
  assert.equal(objectiveEdit('  '), null);
  assert.deepEqual(objectiveEdit(' Sếp có thể … '), { objective: 'Sếp có thể …' });
  const rel = { from: 1, to: 2, kind: 'contrastive_usage', note: 'x' };
  assert.deepEqual(removeRelationEdit(rel), { remove_relations: [[1, 2, 'contrastive_usage']] });
  assert.equal(relationLabel(rel, { 1: '見る', 2: '見せる' }), '見る ↔ 見せる');
  assert.equal(relationLabel(rel, {}), '#1 ↔ #2');
});
