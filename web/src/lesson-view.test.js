import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  BLOCK_TYPES,
  BLOCK_TITLES,
  LOGIC_ROLES,
  knownBlocks,
  comparisonRows,
  directionRows,
  timelineRows,
  exampleParts,
  skillLine,
  defaultLessonTab,
} from './lesson-view.js';
import registry from '../../server/science/methods.json' with { type: 'json' };

test('bộ 9 khối khớp máy chủ và mọi khối có tiêu đề; cách dạy chỉ dùng khối đã biết', () => {
  assert.equal(BLOCK_TYPES.length, 9);
  for (const b of BLOCK_TYPES) assert.ok(BLOCK_TITLES[b], b);
  for (const s of registry.teaching_skills) {
    for (const b of [...s.key_blocks, ...s.blocks]) assert.ok(BLOCK_TYPES.includes(b), `${s.id}: ${b}`);
    assert.ok(skillLine({ skill: s.id }), `${s.id}: thiếu nhãn cách giảng`);
  }
  assert.deepEqual(Object.keys(LOGIC_ROLES).sort(), ['cause', 'condition', 'contrast', 'result']);
});

test('khối lạ trong bản lưu bị bỏ, không vỡ trang', () => {
  const l = { blocks: [{ type: 'core', text_vi: 'x' }, { type: 'chart' }, null] };
  assert.deepEqual(knownBlocks(l).map((b) => b.type), ['core']);
  assert.deepEqual(knownBlocks(null), []);
});

test('bảng so sánh đưa mẫu đang học lên đầu', () => {
  const rows = comparisonRows(
    {
      items: [
        { pattern_id: 2, pattern: '〜てはいけない', use_vi: 'Không được phép' },
        { pattern_id: 1, pattern: '〜わけにはいかない', use_vi: 'Hoàn cảnh không cho phép' },
      ],
    },
    1,
  );
  assert.deepEqual(rows.map((r) => [r.id, r.self]), [[1, true], [2, false]]);
});

test('sơ đồ hướng dùng nhãn nút; trục thời gian chỉ đánh dấu lúc nói hợp lệ', () => {
  const d = directionRows({
    nodes: [{ id: 'a', label_vi: 'tôi' }, { id: 'b', label_vi: 'bạn' }],
    arrows: [{ from: 'a', to: 'b', label_ja: 'あげる' }],
  });
  assert.deepEqual(d, [{ from: 'tôi', to: 'bạn', verb: 'あげる', note: '' }]);
  const t = timelineRows({ events: [{ label_vi: 'ăn' }, { label_vi: 'nói' }], now_index: 1 });
  assert.deepEqual(t.map((e) => e.now), [false, true]);
  assert.ok(timelineRows({ events: [{ label_vi: 'a' }], now_index: 4 }).every((e) => !e.now));
});

test('ví dụ có tách thành phần; bài cách giảng khác hiện trước', () => {
  assert.equal(exampleParts({ ja: 'x' }), null);
  assert.equal(exampleParts({ parts: [{ text: '電車' }, { text: 'で' }] }).length, 2);
  assert.equal(skillLine({ skill: 'direction' }), 'Cách giảng: sơ đồ hướng');
  assert.equal(skillLine({ skill: 'logic' }, true), 'Cách giảng khác: sơ đồ quan hệ');
  assert.equal(skillLine({ skill: 'lạ' }), '');
  assert.equal(defaultLessonTab({ lesson: {}, lesson_alt: {} }), 'alt');
  assert.equal(defaultLessonTab({ lesson: {} }), 'main');
  assert.equal(defaultLessonTab({}), 'none');
});

test('ký hiệu tiếng Anh trong công thức đổi sang tiếng Việt', async () => {
  const { formulaPart, vietSlots } = await import('./lesson-view.js');
  assert.equal(formulaPart('N'), 'Danh từ');
  assert.equal(formulaPart('N1'), 'Danh từ 1');
  assert.equal(formulaPart('N (địa điểm)'), 'Danh từ (địa điểm)');
  assert.equal(formulaPart('V'), 'Động từ');
  assert.equal(formulaPart('V di chuyển'), 'Động từ di chuyển');
  assert.equal(formulaPart('Vます語幹'), 'Gốc động từ thể ます');
  assert.equal(formulaPart('Vる'), 'Động từ thể từ điển');
  assert.equal(formulaPart('を'), 'を');
  assert.equal(formulaPart('Nも'), 'Nも');
  assert.equal(formulaPart('N / tính từ đuôi な'), 'Danh từ / tính từ đuôi な');
  assert.equal(vietSlots('Gắn sau danh từ: Noun + を'), 'Gắn sau danh từ: Danh từ + を');
});
