import { test } from 'node:test';
import assert from 'node:assert/strict';
import { modeOf, wrongExample, reteachOf, highlightLiteral, hanVietNote, sessionInsight } from './study-extras.js';

const ex = { text: '学生です。', translation_vi: { value: 'Là học sinh.' } };
const wordCard = (extra = {}) => ({
  card_id: 1,
  word: { id: 5, written: '学生', reading: 'がくせい', meanings_vi: { value: ['học sinh'] }, meanings: ['student'], examples: [ex] },
  ...extra,
});

test('nhãn chế độ: ba chế độ, máy chủ cũ không có nhãn', () => {
  assert.deepEqual(modeOf({ mode: 'intervene' }), { key: 'intervene', label: 'Coach can thiệp' });
  assert.equal(modeOf({ mode: 'new' }).label, 'Học mới');
  assert.equal(modeOf({ mode: 'review' }).label, 'Ôn');
  assert.equal(modeOf({}), null);
  assert.equal(modeOf({ mode: 'lạ' }), null);
});

test('câu ví dụ chỉ hiện sau khi sai, ở thẻ từ có ví dụ', () => {
  assert.equal(wrongExample(wordCard(), null), null);
  assert.equal(wrongExample(wordCard(), { correct: true }), null);
  assert.equal(wrongExample(wordCard(), { correct: false }), ex);
  // Xem đáp án cũng là chưa đúng.
  assert.equal(wrongExample(wordCard(), { correct: false, gaveUp: true }), ex);
  assert.equal(wrongExample({ word: { examples: [] } }, { correct: false }), null);
  assert.equal(wrongExample({ grammar: { id: 1 }, word: { examples: [ex] } }, { correct: false }), null);
});

test('giảng lại chỉ ở câu Coach can thiệp, sau khi trả lời', () => {
  const card = wordCard({ mode: 'intervene', intervene: { days: 2, skill: 'meaning', note: 'Sếp đã gặp khó…' } });
  assert.equal(reteachOf(card, null), null);
  assert.equal(reteachOf(wordCard({ mode: 'review' }), { correct: false }), null);
  const r = reteachOf(card, { correct: true });
  assert.equal(r.kind, 'word');
  assert.equal(r.reading, 'がくせい');
  assert.deepEqual(r.meaning, { text: 'học sinh', provisional: false });
  assert.equal(r.example, ex);
  assert.equal(r.note, 'Sếp đã gặp khó…');

  const kana = reteachOf({ mode: 'intervene', word: { written: 'これ', reading: 'これ', meanings: ['this'] } }, { correct: false });
  assert.equal(kana.reading, '');
  assert.deepEqual(kana.meaning, { text: 'this', provisional: true });

  const k = reteachOf(
    { mode: 'intervene', kanji: { literal: '学', han_viet: ['HỌC'], meanings: ['study'], words: [1, 2, 3, 4, 5] } },
    { correct: false },
  );
  assert.equal(k.kind, 'kanji');
  assert.equal(k.hanViet, 'HỌC');
  assert.equal(k.words.length, 4);

  const g = reteachOf({ mode: 'intervene', grammar: { explanation_vi: { value: 'Giải thích' } } }, { correct: false });
  assert.deepEqual(g, { kind: 'grammar', note: '', explanation: 'Giải thích' });
});

test('tô chữ Hán trong từ', () => {
  assert.deepEqual(highlightLiteral('学生', '学'), [
    { text: '学', hit: true },
    { text: '生', hit: false },
  ]);
  assert.deepEqual(highlightLiteral('大学', '学'), [
    { text: '大', hit: false },
    { text: '学', hit: true },
  ]);
  assert.deepEqual(highlightLiteral('人々', '学'), [{ text: '人々', hit: false }]);
  assert.deepEqual(highlightLiteral('学学', '学'), [
    { text: '学', hit: true },
    { text: '学', hit: true },
  ]);
});

test('âm Hán Việt chỉ do AI điền thì ghi rõ', () => {
  assert.equal(hanVietNote({ han_viet: ['ĐỘNG'], han_viet_verified: false }), 'AI đoán, chưa có trong dữ liệu gốc');
  assert.equal(hanVietNote({ han_viet: ['HỌC'], han_viet_verified: true }), '');
  assert.equal(hanVietNote({ han_viet: ['HỌC'] }), '');
  assert.equal(hanVietNote({ han_viet: [], han_viet_verified: false }), '');
});

test('nhận xét của Coach cho buổi vừa xong: sự kiện sau buổi học, tạo từ lúc bắt đầu', () => {
  const since = '2026-12-11T08:00:00Z';
  const items = [
    { id: 3, event: 'weekly', text: 'tuần', created_at: '2026-12-11T08:10:00Z' },
    { id: 2, event: 'session', text: 'buổi này', created_at: '2026-12-11T08:09:00Z' },
    { id: 1, event: 'session', text: 'buổi trước', created_at: '2026-12-10T20:00:00Z' },
  ];
  assert.equal(sessionInsight({ items }, since).id, 2);
  assert.equal(sessionInsight({ items: items.slice(2) }, since), null);
  assert.equal(sessionInsight({ items }, ''), null);
  assert.equal(sessionInsight(null, since), null);
});
