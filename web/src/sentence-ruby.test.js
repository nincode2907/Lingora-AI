import { test } from 'node:test';
import assert from 'node:assert/strict';
import { rubySegments, readingLine, kataToHira, supportLines, markSupport, glossSegments, glossOf } from './sentence-ruby.js';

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

const base = (surface, b, reading) => ({ surface, base: b, reading, content: true, item_id: null });
const flat = (s) => rubySegments(s)?.map((x) => (x.parts ?? [x]).map((p) => (p.rt ? `[${p.text}:${p.rt}]` : p.text)).join('')).join('|') ?? null;

test('từ đã chia: furigana chỉ nằm trên chữ Hán, không lấy cách đọc dạng từ điển đặt lên cả từ', () => {
  assert.equal(
    flat({ text: '住所が変わりました。', reading: 'じゅうしょがかわりました。', tokens: [base('住所', '住所', 'じゅうしょ'), base('が', 'が', 'が'), base('変わり', '変わる', 'かわる'), base('ました', 'ます', 'ます'), base('。', '。', '')] }),
    '[住所:じゅうしょ]|が|[変:か]わり|ました|。',
  );
});

test('cách đọc của thành phần không khớp cả câu thì suy từ cách đọc cả câu', () => {
  assert.equal(
    flat({ text: '一つください。', reading: 'ひとつ ください。', tokens: [base('一つ', '一', 'いち'), base('ください', 'くださる', 'くださる')] }),
    '[一:ひと]つ|ください|。',
  );
  assert.equal(
    flat({ text: '先生が来ました。', reading: 'せんせいがきました。', tokens: [base('先生', '先生', 'せんせい'), base('が', 'が', 'が'), base('来ました', '来る', 'くる')] }),
    '[先生:せんせい]|が|[来:き]ました|。',
  );
  // Hai cách chia đều khớp: không đoán, hiện dòng kana cả câu.
  assert.equal(rubySegments({ text: '母は花', reading: 'ははははな', tokens: [base('母', '母', 'x'), base('は', 'は', 'は'), base('花', '花', 'x')] }), null);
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

test('từ hỗ trợ: dạng từ điển, cách đọc khi khác chữ, nghĩa và nguồn', () => {
  const lines = supportLines([
    { surface: '週末', item_id: 1, written: '週末', reading: 'しゅうまつ', meaning: { value: 'cuối tuần', origin: 'ai' } },
    { surface: '出かけ', item_id: 2, written: '出かける', reading: 'でかける', meaning: { value: 'to go out', origin: 'en' } },
    { surface: 'とても', item_id: 3, written: 'とても', reading: 'とても', meaning: { value: 'rất', origin: 'manual' } },
    { surface: '雨', written: '雨', reading: '' },
    { surface: 'スーパー', item_id: null, written: 'スーパー', reading: 'スーパー', meaning: { value: 'supermarket', origin: 'jmdict' } },
  ]);
  assert.deepEqual(
    lines.map((l) => [l.text, l.reading, l.meaning, l.note]),
    [
      ['週末', 'しゅうまつ', 'cuối tuần', 'AI điền'],
      ['出かける', 'でかける', 'to go out', 'tiếng Anh, tạm'],
      ['とても', '', 'rất', ''],
      ['雨', '', '', 'chưa có trong kho'],
      ['スーパー', '', 'supermarket', 'ngoài danh sách học, nghĩa JMdict tiếng Anh'],
    ],
  );
  assert.deepEqual(supportLines(null), []);
  const segs = markSupport([{ text: '週末', rt: 'しゅうまつ' }, { text: 'に' }], [{ surface: '週末', written: '週末' }]);
  assert.equal(segs[0].support, true);
  assert.equal(segs[1].support, undefined);
});

test('chú thích ngay trên chữ: tách câu theo từ hỗ trợ, từ dài khớp trước, không chồng nhau', () => {
  const words = [
    { surface: '犬', written: '犬', reading: 'いぬ', meaning: { value: 'chó', origin: 'ai' } },
    { surface: '庭', written: '庭', reading: 'にわ', meaning: { value: 'khu vườn', origin: 'ai' } },
    { surface: '庭園', written: '庭園', reading: 'ていえん', meaning: { value: 'vườn cảnh', origin: 'ai' } },
  ];
  const segs = glossSegments('犬は庭に、犬も庭園に＿＿います。', words);
  assert.deepEqual(
    segs.map((s) => [s.text, s.gloss?.meaning ?? null]),
    [
      ['犬', 'chó'],
      ['は', null],
      ['庭', 'khu vườn'],
      ['に、', null],
      ['犬', 'chó'],
      ['も', null],
      ['庭園', 'vườn cảnh'],
      ['に＿＿います。', null],
    ],
  );
  assert.equal(segs[0].gloss.reading, 'いぬ');
  assert.equal(segs[0].gloss.note, 'AI điền');
  assert.deepEqual(glossSegments('ねこ', []), [{ text: 'ねこ' }]);
  assert.deepEqual(glossSegments('', words), [{ text: '' }]);
  assert.equal(glossOf('庭', words).meaning, 'khu vườn');
  assert.equal(glossOf('猫', words), null);
});
