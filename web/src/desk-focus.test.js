import { test } from 'node:test';
import assert from 'node:assert/strict';
import { shouldFocus } from './desk-focus.js';

test('ô gõ nhận con trỏ sau khi bấm nút, không giành khi đang gõ chỗ khác hay trên điện thoại', () => {
  const node = { tagName: 'INPUT' };
  const base = { desktop: true, locked: false, dialogOpen: false, node };
  assert.equal(shouldFocus({ ...base, active: { tagName: 'BUTTON' } }), true);
  assert.equal(shouldFocus({ ...base, active: { tagName: 'BODY' } }), true);
  assert.equal(shouldFocus({ ...base, active: { tagName: 'TEXTAREA' } }), false);
  assert.equal(shouldFocus({ ...base, active: { tagName: 'BODY' }, desktop: false }), false);
  assert.equal(shouldFocus({ ...base, active: { tagName: 'BODY' }, locked: true }), false);
  assert.equal(shouldFocus({ ...base, active: { tagName: 'BODY' }, dialogOpen: true }), false);
});
