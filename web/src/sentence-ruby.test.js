import { test } from 'node:test';
import assert from 'node:assert/strict';
import { rubySegments, readingLine, kataToHira } from './sentence-ruby.js';

const tok = (surface, reading) => ({ surface, base: surface, reading, content: true, item_id: null });

test('furigana từng chữ từ thành phần đã lưu, katakana đổi sang hiragana', () => {
  const s = {
    text: '一日、日本語を勉強します。',
    reading: 'いちにち、にほんごをべんきょうします。',
    tokens: [tok('一日', 'イチニチ'), tok('、', ''), tok('日本語', 'ニホンゴ'), tok('を', 'ヲ'), tok('勉強', 'ベンキョウ'), tok('します', 'シマス'), tok('。', '')],
  };
  const segs = rubySegments(s);
  assert.deepEqual(segs.filter((x) => x.rt), [
    { text: '一日', rt: 'いちにち' },
    { text: '日本語', rt: 'にほんご' },
    { text: '勉強', rt: 'べんきょう' },
  ]);
  assert.equal(segs.map((x) => x.text).join(''), s.text, 'ghép lại đúng câu');
});

test('thành phần không khớp câu hoặc không có thì dùng dòng kana cả câu', () => {
  const s = { text: '犬です。', reading: 'いぬです。', tokens: [tok('猫', 'ネコ')] };
  assert.equal(rubySegments(s), null);
  assert.equal(readingLine(s), 'いぬです。');
  assert.equal(rubySegments({ text: '犬です。', tokens: [] }), null);
});

test('không có cách đọc đã lưu thì không hiện gì thêm', () => {
  assert.equal(readingLine({ text: '犬です。', reading: null }), null);
  assert.equal(readingLine({ text: '犬です。', reading: '  ' }), null);
  assert.equal(readingLine({ text: 'いぬです。', reading: 'いぬです。' }), null, 'câu toàn kana không lặp lại');
  assert.equal(rubySegments({ text: 'いぬです。', tokens: [tok('いぬ', 'イヌ'), tok('です', 'デス'), tok('。', '')] }), null);
  assert.equal(kataToHira('ガクセイ'), 'がくせい');
});
