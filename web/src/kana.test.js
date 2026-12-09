// Kiểm tiện ích kana (chạy: `npm test`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { toHiragana, normalizeKana, isKanaOnly, hasLatin } from './kana.js';

test('katakana đổi sang hiragana, trường âm giữ nguyên', () => {
  assert.equal(toHiragana('ガクセイ'), 'がくせい');
  assert.equal(toHiragana('コーヒー'), 'こーひー');
  assert.equal(toHiragana('がくせい'), 'がくせい');
});

test('chuẩn hoá giống máy chủ: bỏ khoảng trắng và dấu chấm giữa', () => {
  assert.equal(normalizeKana(' ガク　セイ '), 'がくせい');
  assert.equal(normalizeKana('ア・イ'), 'あい');
});

test('nhận ra chữ Latinh và chuỗi chỉ có kana', () => {
  assert.equal(isKanaOnly('がくせい'), true);
  assert.equal(isKanaOnly('ガク セイ'), true);
  assert.equal(isKanaOnly('gakusei'), false);
  assert.equal(isKanaOnly('学生'), false);
  assert.equal(isKanaOnly(''), false);
  assert.equal(hasLatin('gakusei'), true);
  assert.equal(hasLatin('がくせい'), false);
});
