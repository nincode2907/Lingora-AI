import test from 'node:test';
import assert from 'node:assert/strict';
import { decodeJapaneseText, japaneseScore, plainQuotes, plainQuotesDeep } from './text-decode.js';

// Byte mẫu viết tay (không cần thư viện mã hoá): 「日本語の文章です。」
const TEXT = '日本語の文章です。';
const UTF8 = new TextEncoder().encode(TEXT);
const SJIS = Uint8Array.from([
  0x93, 0xfa, 0x96, 0x7b, 0x8c, 0xea, 0x82, 0xcc, 0x95, 0xb6, 0x8f, 0xcd, 0x82, 0xc5, 0x82, 0xb7, 0x81, 0x42,
]);
const EUC = Uint8Array.from([
  0xc6, 0xfc, 0xcb, 0xdc, 0xb8, 0xec, 0xa4, 0xce, 0xca, 0xb8, 0xbe, 0xcf, 0xa4, 0xc7, 0xa4, 0xb9, 0xa1, 0xa3,
]);

test('UTF-8 có và không có BOM', () => {
  assert.deepEqual(decodeJapaneseText(UTF8), { text: TEXT, encoding: 'utf-8' });
  const bom = Uint8Array.from([0xef, 0xbb, 0xbf, ...UTF8]);
  assert.deepEqual(decodeJapaneseText(bom.buffer), { text: TEXT, encoding: 'utf-8' });
});

test('Shift_JIS', () => {
  assert.deepEqual(decodeJapaneseText(SJIS), { text: TEXT, encoding: 'shift_jis' });
});

test('EUC-JP', () => {
  assert.deepEqual(decodeJapaneseText(EUC), { text: TEXT, encoding: 'euc-jp' });
});

test('UTF-16LE có BOM', () => {
  const units = [0xfeff, ...[...TEXT].map((c) => c.charCodeAt(0))];
  const bytes = new Uint8Array(units.length * 2);
  units.forEach((u, i) => {
    bytes[2 * i] = u & 0xff;
    bytes[2 * i + 1] = u >> 8;
  });
  assert.deepEqual(decodeJapaneseText(bytes), { text: TEXT, encoding: 'utf-16le' });
});

test('chữ Nhật được điểm cao hơn chữ giải mã nhầm', () => {
  assert.ok(japaneseScore(TEXT) > 0.9);
  assert.ok(japaneseScore('ｱｲｳ\u0085') < 0);
  assert.equal(japaneseScore('   '), 0);
});

test('plainQuotes: «x» thành “x”, chuỗi không có «» giữ nguyên', () => {
  assert.equal(plainQuotes('Âm Hán Việt «gian vi» không thể hiện rõ nghĩa.'), 'Âm Hán Việt “gian vi” không thể hiện rõ nghĩa.');
  assert.equal(plainQuotes('Học 22 từ của « Từ vựng N5 · phần 1 »'), 'Học 22 từ của “Từ vựng N5 · phần 1”');
  assert.equal(plainQuotes('không đổi'), 'không đổi');
  assert.equal(plainQuotes(null), null);
  assert.equal(plainQuotes(3), 3);
});

test('plainQuotesDeep: đổi mọi chuỗi lồng nhau, giữ nguyên chất liệu trả lời', () => {
  const data = {
    reason: 'Từ trong bài «Từ vựng N5»',
    word: { han_viet_warning: { value: '«gian vi» dễ hiểu sai', origin: 'ai' } },
    list: ['«a»', 1, null, true],
    exercise: { options: ['«giữ»'], data: { pieces: ['«x»'], lefts: ['«l»'], rights: ['«r»'] } },
    hints: [{ eliminate: '«o»', text: '«t»' }],
  };
  const out = plainQuotesDeep(data);
  assert.equal(out.reason, 'Từ trong bài “Từ vựng N5”');
  assert.equal(out.word.han_viet_warning.value, '“gian vi” dễ hiểu sai');
  assert.deepEqual(out.list, ['“a”', 1, null, true]);
  assert.deepEqual(out.exercise.options, ['«giữ»']);
  assert.deepEqual(out.exercise.data.pieces, ['«x»']);
  assert.deepEqual(out.exercise.data.lefts, ['«l»']);
  assert.equal(out.hints[0].eliminate, '«o»');
  assert.equal(out.hints[0].text, '“t”');
  // Không sửa đối tượng gốc.
  assert.equal(data.reason, 'Từ trong bài «Từ vựng N5»');
});

test('phương án đã lưu giữ nguyên ở tầng dữ liệu (gửi máy chủ chấm), chỉ đổi khi vẽ chữ', () => {
  const data = plainQuotesDeep({ stem: '«a»', options: ['«b»'] });
  assert.equal(data.stem, '“a”');
  assert.deepEqual(data.options, ['«b»']);
  assert.equal(plainQuotes(data.options[0]), '“b”');
});
