import test from 'node:test';
import assert from 'node:assert/strict';
import { answerKeyAction, choiceOptionsOf, digitOf, eliminatedIndexes, hotkeyLabel, isControlTarget, isTypingTarget } from './answer-keys.js';

const BODY = { tagName: 'BODY', closest: () => null };
const key = (k, extra = {}) => ({ key: k, code: /^[0-9]$/.test(k) ? `Digit${k}` : k === ' ' ? 'Space' : k, target: BODY, ...extra });
const open = { count: 4, answered: false, busy: false };
const done = { count: 4, answered: true, busy: false };

test('phím 1–4 chọn phương án theo thứ tự', () => {
  assert.deepEqual(answerKeyAction(key('1'), open), { type: 'choose', index: 0 });
  assert.deepEqual(answerKeyAction(key('4'), open), { type: 'choose', index: 3 });
});

test('bàn phím số và bàn phím không phải QWERTY (theo vị trí phím)', () => {
  assert.deepEqual(answerKeyAction({ key: '2', code: 'Numpad2', target: BODY }, open), { type: 'choose', index: 1 });
  // AZERTY: phím số 3 không giữ Shift cho ra "\"" nhưng code vẫn là Digit3.
  assert.deepEqual(answerKeyAction({ key: '"', code: 'Digit3', target: BODY }, open), { type: 'choose', index: 2 });
  assert.equal(digitOf({ key: 'a', code: 'KeyA' }), -1);
});

test('phím vượt số phương án hoặc phương án đã bị gợi ý loại thì bỏ qua', () => {
  assert.equal(answerKeyAction(key('5'), open), null);
  assert.equal(answerKeyAction(key('2'), { ...open, eliminated: [1] }), null);
  assert.deepEqual(answerKeyAction(key('3'), { ...open, eliminated: [1] }), { type: 'choose', index: 2 });
});

test('phím 0 là "Không biết" chỉ ở màn có lựa chọn đó', () => {
  assert.equal(answerKeyAction(key('0'), open), null);
  assert.deepEqual(answerKeyAction(key('0'), { ...open, zero: true }), { type: 'unknown' });
});

test('Enter / Space sang câu chỉ khi đã có kết quả', () => {
  assert.equal(answerKeyAction(key('Enter'), open), null);
  assert.equal(answerKeyAction(key(' '), open), null);
  assert.deepEqual(answerKeyAction(key('Enter'), done), { type: 'next' });
  assert.deepEqual(answerKeyAction(key(' '), done), { type: 'next' });
  assert.deepEqual(answerKeyAction({ key: 'Enter', code: 'NumpadEnter', target: BODY }, done), { type: 'next' });
});

test('đã có kết quả thì phím số thôi tác dụng', () => {
  assert.equal(answerKeyAction(key('2'), done), null);
});

test('giữ phím, phím kèm Ctrl/Alt/Meta, đang bận hoặc bị chặn thì bỏ qua', () => {
  assert.equal(answerKeyAction(key('1', { repeat: true }), open), null);
  assert.equal(answerKeyAction(key('Enter', { repeat: true }), done), null);
  assert.equal(answerKeyAction(key('1', { ctrlKey: true }), open), null);
  assert.equal(answerKeyAction(key('1', { altKey: true }), open), null);
  assert.equal(answerKeyAction(key('1', { metaKey: true }), open), null);
  assert.equal(answerKeyAction(key('1'), { ...open, busy: true }), null);
  assert.equal(answerKeyAction(key('Enter'), { ...done, blocked: true }), null);
});

test('đang gõ trong ô nhập hoặc focus ở thanh điều hướng thì bỏ qua', () => {
  for (const tagName of ['INPUT', 'TEXTAREA', 'SELECT']) {
    assert.equal(answerKeyAction(key('1', { target: { tagName } }), open), null, tagName);
  }
  assert.equal(answerKeyAction(key('1', { target: { tagName: 'DIV', isContentEditable: true } }), open), null);
  const inNav = { tagName: 'A', closest: (sel) => (sel === 'nav' ? {} : null), hasAttribute: () => true };
  assert.equal(answerKeyAction(key('1', { target: inNav }), open), null);
  assert.equal(isTypingTarget(BODY), false);
});

test('nút hay liên kết đang focus tự xử lý Enter / Space; phím số vẫn chọn', () => {
  const button = { tagName: 'BUTTON', closest: () => null };
  assert.equal(answerKeyAction(key('Enter', { target: button }), done), null);
  assert.equal(answerKeyAction(key(' ', { target: button }), done), null);
  assert.deepEqual(answerKeyAction(key('1', { target: button }), open), { type: 'choose', index: 0 });
  assert.equal(isControlTarget({ tagName: 'A', hasAttribute: (a) => a === 'href' }), true);
  assert.equal(isControlTarget({ tagName: 'A', hasAttribute: () => false }), false);
  assert.equal(isControlTarget({ tagName: 'SUMMARY' }), true);
});

test('nhãn phím trên phương án', () => {
  assert.equal(hotkeyLabel(0), '1');
  assert.equal(hotkeyLabel(8), '9');
  assert.equal(hotkeyLabel(9), '');
});

test('phương án của thẻ ôn: chọn nghĩa, bài ngữ pháp dạng chọn, dạng khác', () => {
  assert.deepEqual(choiceOptionsOf({ exercise: { type: 'choice', options: ['a', 'b'] } }), ['a', 'b']);
  assert.deepEqual(choiceOptionsOf({ grammar: {}, exercise: { type: 'choice', data: { options: ['x'] } } }), ['x']);
  assert.deepEqual(choiceOptionsOf({ exercise: { type: 'kana_input' } }), []);
  assert.deepEqual(choiceOptionsOf({ exercise: { type: 'flip' } }), []);
  assert.deepEqual(choiceOptionsOf(null), []);
});

test('chỉ số phương án đã bị gợi ý loại', () => {
  assert.deepEqual(eliminatedIndexes(['a', 'b', 'c'], [{ eliminate: 'c' }, { text: 'gợi ý' }]), [2]);
  assert.deepEqual(eliminatedIndexes(['a'], null), []);
});
