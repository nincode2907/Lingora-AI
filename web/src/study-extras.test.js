import { test } from 'node:test';
import assert from 'node:assert/strict';
import { modeOf, wrongExample, reteachOf, highlightLiteral, studyHanViet, inWordReading, sessionInsight, nextDueText } from './study-extras.js';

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
  const card = wordCard({ mode: 'intervene', intervene: { days: 2, skill: 'meaning', round: 1, method: 'restate', note: 'Sếp đã gặp khó…' } });
  assert.equal(reteachOf(card, null), null);
  assert.equal(reteachOf(wordCard({ mode: 'review' }), { correct: false }), null);
  const r = reteachOf(card, { correct: false });
  assert.equal(r.kind, 'word');
  assert.equal(r.title, 'Em giảng lại');
  assert.equal(r.reading, 'がくせい');
  assert.deepEqual(r.meaning, { text: 'học sinh', provisional: false });
  assert.equal(r.example, ex);
  assert.deepEqual(r.parts, []);
  assert.equal(r.note, 'Sếp đã gặp khó…');

  const kana = reteachOf({ mode: 'intervene', word: { written: 'これ', reading: 'これ', meanings: ['this'] } }, { correct: false });
  assert.equal(kana.reading, '');
  assert.deepEqual(kana.meaning, { text: 'this', provisional: true });
});

test('can thiệp phân nhánh theo kết quả: tự đúng thì ghi nhận, đúng nhờ gợi ý thì củng cố ngắn', () => {
  const card = wordCard({ mode: 'intervene', intervene: { round: 2, method: 'alternate', parts: [{ literal: '学' }] } });
  const own = reteachOf(card, { correct: true, hintsUsed: 0 });
  assert.equal(own.kind, 'affirm');
  assert.equal(own.title, 'Lần này sếp đã tự nhớ được');
  assert.match(own.text, /không cần gợi ý/);
  const hinted = reteachOf(card, { correct: true, hintsUsed: 1 });
  assert.equal(hinted.kind, 'word');
  assert.equal(hinted.title, 'Củng cố ngắn');
  assert.equal(hinted.example, null);
  assert.deepEqual(hinted.parts, []);
  // «Em đoán thôi» hay gợi ý đã lộ đáp án: chưa phải tự nhớ, giảng lại như câu sai.
  assert.notEqual(reteachOf(card, { correct: true, hintsUsed: 0, guessed: true }).kind, 'affirm');
  assert.equal(reteachOf(card, { correct: true, hintsUsed: 1, hintRevealed: true }).title, 'Em giảng theo cách khác: tách từng chữ Hán');
  // Xem đáp án vẫn là chưa nhớ: giảng lại (vòng sau đổi cách).
  assert.equal(reteachOf(card, { correct: false, gaveUp: true }).title, 'Em giảng theo cách khác: tách từng chữ Hán');
});

test('giảng lại mà vẫn sai thì vòng sau đổi cách giảng', () => {
  const parts = [{ literal: '学', han_viet: 'HỌC', meaning: 'học' }];
  const w = reteachOf(wordCard({ mode: 'intervene', intervene: { round: 2, method: 'alternate', parts } }), { correct: false });
  assert.equal(w.title, 'Em giảng theo cách khác: tách từng chữ Hán');
  assert.deepEqual(w.parts, parts);

  const kanji = { literal: '学', han_viet: ['HỌC'], meanings: ['study'], mnemonic: { value: 'mẹo' }, words: [1, 2, 3, 4, 5] };
  const k1 = reteachOf({ mode: 'intervene', intervene: { method: 'restate' }, kanji }, { correct: false });
  assert.equal(k1.kind, 'kanji');
  assert.equal(k1.hanViet, 'HỌC');
  assert.equal(k1.mnemonic, 'mẹo');
  assert.deepEqual(k1.words, []);
  const k2 = reteachOf({ mode: 'intervene', intervene: { method: 'alternate' }, kanji }, { correct: false });
  assert.equal(k2.words.length, 4);
  assert.equal(k2.mnemonic, '');

  const grammar = { explanation_vi: { value: 'Giải thích' }, explanation_alt: { value: 'Cách khác' } };
  assert.equal(reteachOf({ mode: 'intervene', intervene: { method: 'restate' }, grammar }, { correct: false }).explanation, 'Giải thích');
  assert.equal(reteachOf({ mode: 'intervene', intervene: { method: 'alternate' }, grammar }, { correct: false }).explanation, 'Cách khác');
  // Chưa có cách giảng khác thì dùng lại giải thích đã có.
  const g2 = { explanation_vi: { value: 'Giải thích' } };
  assert.equal(reteachOf({ mode: 'intervene', intervene: { method: 'alternate' }, grammar: g2 }, { correct: false }).explanation, 'Giải thích');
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

test('âm Hán Việt chỉ do AI điền không hiện khi học', () => {
  assert.deepEqual(studyHanViet({ han_viet: ['ĐỘNG'], han_viet_verified: false }), { text: '', unverified: true });
  assert.deepEqual(studyHanViet({ han_viet: ['HỌC', 'HỘC'], han_viet_verified: true }), { text: 'HỌC, HỘC', unverified: false });
  assert.equal(studyHanViet({ han_viet: ['HỌC'] }).text, 'HỌC');
  assert.deepEqual(studyHanViet({ han_viet: [], han_viet_verified: false }), { text: '', unverified: false });
  const r = reteachOf({ mode: 'intervene', kanji: { literal: '働', han_viet: ['ĐỘNG'], han_viet_verified: false, meanings: [] } }, { correct: false });
  assert.equal(r.hanViet, '');
});

test('cách đọc trong từ: biến âm ghi kèm âm gốc', () => {
  assert.equal(inWordReading({ kanji_reading: 'がっ', kanji_reading_base: 'ガク' }), 'ガク → がっ');
  assert.equal(inWordReading({ kanji_reading: 'がく' }), 'がく');
  assert.equal(inWordReading({ kanji_reading: null }), '');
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

test('lượt ôn kế tiếp: hôm nay nói giờ, ngày khác chỉ nói ngày', () => {
  const now = new Date(2026, 11, 16, 8, 0);
  const at = (d, h, m) => new Date(2026, 11, d, h, m).toISOString();
  assert.equal(nextDueText(at(16, 8, 5), now), 'Thẻ kế tiếp quay lại lúc 08:05 hôm nay.');
  assert.equal(nextDueText(at(17, 14, 5), now), 'Lượt ôn kế tiếp: ngày mai (17/12).');
  assert.equal(nextDueText(at(20, 1, 0), now), 'Lượt ôn kế tiếp: ngày 20/12.');
});
