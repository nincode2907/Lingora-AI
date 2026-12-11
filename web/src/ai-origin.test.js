import { test } from 'node:test';
import assert from 'node:assert/strict';
import { joinLabels, aiFieldsOfWord, aiFieldsOfKanji, aiFieldsOfGrammar } from './ai-origin.js';

const sv = (value, origin) => ({ value, origin });

test('ghép nhãn: chữ đầu viết hoa, “và” trước nhãn cuối', () => {
  assert.equal(joinLabels([]), '');
  assert.equal(joinLabels(['nghĩa']), 'Nghĩa');
  assert.equal(joinLabels(['nghĩa', 'câu ví dụ', 'âm Hán Việt']), 'Nghĩa, câu ví dụ và âm Hán Việt');
});

test('thẻ từ: chỉ liệt kê phần AI soạn, không liệt kê phần gốc hay sếp sửa', () => {
  const word = {
    meanings_vi: sv(['học sinh'], 'ai'),
    han_viet: sv('học sinh', 'ai'),
    han_viet_warning: sv('', 'ai'),
    examples: [{ origin: 'ai', translation_vi: sv('Tôi là học sinh.', 'ai') }],
  };
  assert.deepEqual(aiFieldsOfWord(word), ['nghĩa', 'câu ví dụ', 'âm Hán Việt']);
  // Sếp sửa nghĩa, Hán Việt từ dữ liệu gốc: chỉ còn câu ví dụ.
  word.meanings_vi = sv(['học trò'], 'manual');
  word.han_viet = sv('học sinh', 'source');
  assert.deepEqual(aiFieldsOfWord(word), ['câu ví dụ']);
  assert.deepEqual(aiFieldsOfWord({ meanings_vi: sv([], 'ai'), examples: [] }), []);
  assert.deepEqual(aiFieldsOfWord(null), []);
});

test('kanji và ngữ pháp', () => {
  assert.deepEqual(
    aiFieldsOfKanji({ han_viet: ['nhật'], han_viet_origin: 'ai', meanings_vi: sv(['ngày'], 'manual'), mnemonic: sv('mẹo', 'ai') }),
    ['âm Hán Việt', 'mẹo nhớ'],
  );
  assert.deepEqual(aiFieldsOfKanji({ han_viet: ['nhật'], han_viet_origin: 'source', mnemonic: sv('mẹo', 'manual') }), []);
  const g = { meanings_vi: sv(['vì'], 'ai'), explanation_vi: sv('giải thích', 'ai') };
  assert.deepEqual(aiFieldsOfGrammar(g), ['nghĩa', 'giải thích']);
  assert.deepEqual(aiFieldsOfGrammar(g, { explanation_vi: true }), ['nghĩa'], 'sếp vừa sửa trên thẻ');
});
