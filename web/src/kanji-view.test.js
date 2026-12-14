import test from 'node:test';
import assert from 'node:assert/strict';
import { wordMeaning, freqText } from './kanji-view.js';

test('nghĩa từ: tiếng Việt, rồi nghĩa dịch nhanh, cuối cùng tiếng Anh ghi «chưa dịch»', () => {
  assert.deepEqual(wordMeaning({ meanings_vi: { value: ['', 'người lớn'] }, meanings: ['adult'] }), { text: 'người lớn', english: false });
  assert.deepEqual(wordMeaning({ gloss_vi: { value: 'quan trọng', origin: 'ai' }, meanings: ['important'] }), { text: 'quan trọng', english: false });
  assert.deepEqual(wordMeaning({ meanings: ['university; college'] }), { text: 'university; college', english: true });
  assert.deepEqual(wordMeaning({ meanings: [] }), { text: '', english: false });
});

test('tần suất: hạng trên 2.500 chữ hay gặp trên báo, không có hạng thì không hiện', () => {
  const f = freqText(7);
  assert.equal(f.value, 'hạng 7 / 2.500');
  assert.match(f.note, /2\.500 chữ Hán hay gặp nhất trên báo/);
  assert.equal(freqText(null), null);
  assert.equal(freqText(0), null);
});
