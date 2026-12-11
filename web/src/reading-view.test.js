import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  wordRuby,
  grammarRanges,
  sentenceSegments,
  evidenceOf,
  evidenceMap,
  formatClock,
  markLabel,
} from './reading-view.js';

test('furigana chỉ ghi trên chữ Hán, bỏ okurigana đầu và đuôi', () => {
  assert.deepEqual(wordRuby('食べました', 'たべました'), [{ text: '食', rt: 'た' }, { text: 'べました' }]);
  assert.deepEqual(wordRuby('日本語', 'ニホンゴ'), [{ text: '日本語', rt: 'にほんご' }]);
  assert.deepEqual(wordRuby('お茶', 'おちゃ'), [{ text: 'お' }, { text: '茶', rt: 'ちゃ' }]);
  assert.deepEqual(wordRuby('ある', 'ある'), [{ text: 'ある' }], 'không có chữ Hán');
  assert.deepEqual(wordRuby('本', ''), [{ text: '本' }], 'không có cách đọc');
});

test('mẫu ngữ pháp: mẫu dài trước, không chồng, tìm mọi lần xuất hiện', () => {
  const g = [
    { id: 1, core: 'ている', mark: 'learned' },
    { id: 2, core: 'ています', mark: 'focus' },
  ];
  const r = grammarRanges('見ています。食べている。', g);
  assert.deepEqual(
    r.map((x) => [x.start, x.end, x.id]),
    [
      [1, 5, 2],
      [8, 11, 1],
    ],
  );
});

test('đoạn của câu: từ là nút, mẫu gạch chân, ghép lại đúng câu', () => {
  const s = {
    ja: '学生は本を読んでいます。',
    words: [
      { surface: '学生', reading: 'がくせい' },
      { surface: '本', reading: 'ほん' },
      { surface: '読んで', reading: 'よんで' },
      { surface: '学校', reading: 'がっこう' },
    ],
  };
  const segs = sentenceSegments(s, [{ id: 7, core: 'でいます', mark: 'learned' }]);
  assert.equal(segs.map((x) => x.text).join(''), s.ja);
  const words = segs.filter((x) => x.word !== undefined);
  assert.deepEqual(
    words.map((x) => x.word),
    [0, 1, 2],
    'từ không có trong câu bị bỏ',
  );
  // 読んで chồng lên «でいます» ở chữ で: từ đó cũng mang dấu mẫu; phần còn lại «います» được gạch riêng.
  assert.equal(words[2].gram?.id, 7);
  assert.ok(segs.some((x) => x.word === undefined && x.text === 'います' && x.gram?.id === 7));
  // Bài v1 / câu không có từ: một đoạn nguyên câu.
  assert.deepEqual(sentenceSegments({ ja: 'こんにちは。' }), [{ text: 'こんにちは。' }]);
});

test('câu dẫn chứng sau khi nộp', () => {
  const result = {
    evidence: [
      { question_id: 11, sentence: 0 },
      { question_id: 12, sentence: 2 },
      { question_id: 13, sentence: 2 },
    ],
  };
  assert.equal(evidenceOf(result, 12), 2);
  assert.equal(evidenceOf(result, 99), null);
  assert.equal(evidenceOf(null, 11), null);
  const m = evidenceMap(result, [{ id: 11 }, { id: 12 }, { id: 13 }]);
  assert.deepEqual([...m.entries()], [
    [0, [1]],
    [2, [2, 3]],
  ]);
});

test('đồng hồ luyện thi và nhãn dấu tô', () => {
  assert.equal(formatClock(0), '0:00');
  assert.equal(formatClock(65_400), '1:05');
  assert.equal(formatClock(-5), '0:00');
  assert.equal(markLabel('focus'), 'Đang học');
  assert.equal(markLabel('learned'), 'Đã học');
  assert.equal(markLabel(''), '');
});
