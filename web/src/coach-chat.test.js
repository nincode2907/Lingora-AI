import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  chatContext,
  chatAvailable,
  sameContext,
  pollDelay,
  POLL_LIMIT,
  paragraphs,
  sourceNote,
  paceProposalText,
  itemBadge,
  canSend,
  answerKindLabel,
  isPending,
  proposalState,
} from './coach-chat.js';

test('ngữ cảnh màn: mã màn máy chủ nhận, kèm mục đang xem', () => {
  assert.deepEqual(chatContext({ name: 'home' }), { screen: 'home' });
  assert.deepEqual(chatContext({ name: 'grammar-item', id: 42 }), { screen: 'grammar', item_id: 42 });
  assert.deepEqual(chatContext({ name: 'kanji', ch: '学' }), { screen: 'kanji', kanji: '学' });
  assert.deepEqual(chatContext({ name: 'science' }), { screen: 'other' });
  assert.deepEqual(chatContext(null), { screen: 'other' });
  assert.ok(sameContext(chatContext({ name: 'kanji', ch: '学' }), { screen: 'kanji', kanji: '学' }));
  assert.ok(!sameContext({ screen: 'kanji', kanji: '学' }, { screen: 'kanji', kanji: '生' }));
  assert.ok(!sameContext({ screen: 'home' }, { screen: 'roadmap' }));
});

test('nút Coach có ở mọi màn trừ khảo sát đầu vào', () => {
  for (const name of ['home', 'review', 'quick', 'roadmap', 'progress', 'grammar-item', 'ai']) {
    assert.ok(chatAvailable(name), name);
  }
  assert.ok(!chatAvailable('onboarding'));
});

test('nhịp hỏi lại thưa dần và tổng thời gian chờ vượt thời hạn của máy chủ', () => {
  assert.ok(pollDelay(0) <= pollDelay(10) && pollDelay(10) <= pollDelay(50));
  let total = 0;
  for (let i = 0; i < POLL_LIMIT; i++) total += pollDelay(i);
  // Máy chủ để app trả lời thay sau 8 phút: giao diện phải còn hỏi lại tới lúc đó.
  assert.ok(total > 8 * 60 * 1000, String(total));
});

test('lời đáp tách đoạn, bỏ đoạn rỗng', () => {
  assert.deepEqual(paragraphs('Một.\n\nHai.\n  \nBa.'), ['Một.', 'Hai.', 'Ba.']);
  assert.deepEqual(paragraphs(null), []);
});

test('lời do app soạn được ghi rõ; lời AI và lượt đang chờ thì không', () => {
  assert.match(sourceNote({ status: 'done', source: 'code' }), /app soạn/);
  assert.equal(sourceNote({ status: 'done', source: 'ai' }), '');
  assert.equal(sourceNote({ status: 'pending', source: null }), '');
  assert.ok(isPending({ status: 'pending' }));
  assert.ok(!isPending({ status: 'done' }));
});

test('thẻ đề xuất nhịp học nói rõ từ bao nhiêu sang bao nhiêu', () => {
  assert.equal(paceProposalText({ type: 'pace', minutes: 45, current_minutes: 30 }), 'Đổi nhịp học từ 30 lên 45 phút mỗi ngày');
  assert.equal(paceProposalText({ type: 'pace', minutes: 15, current_minutes: 30 }), 'Đổi nhịp học từ 30 xuống 15 phút mỗi ngày');
  assert.equal(paceProposalText({ type: 'pace', minutes: 45, current_minutes: null }), 'Đổi nhịp học thành 45 phút mỗi ngày');
  assert.equal(paceProposalText({ type: 'method' }), '');
});

test('nhãn thẻ kiến thức và nhãn loại lời đáp', () => {
  assert.equal(itemBadge({ kind: 'grammar', level: 5 }), 'Ngữ pháp · N5');
  assert.equal(itemBadge({ kind: 'word', level: null }), 'Từ');
  assert.equal(answerKindLabel('compare'), 'So sánh phương án');
  assert.equal(answerKindLabel('la'), '');
});

test('chỉ gửi được khi có chữ, không quá dài và không có câu đang chờ', () => {
  assert.ok(canSend('Tại sao?'));
  assert.ok(!canSend(' a '));
  assert.ok(!canSend('Tại sao?', { busy: true }));
  assert.ok(!canSend('x'.repeat(401)));
  assert.ok(canSend('x'.repeat(401), { max: 500 }));
});

test('thẻ đề xuất nhớ quyết định sau khi tải lại', () => {
  assert.equal(proposalState(null), '');
  assert.equal(proposalState({ type: 'pace', minutes: 45, status: 'open' }), '');
  assert.equal(proposalState({ type: 'pace', minutes: 45, status: 'applied' }), 'applied');
  assert.equal(proposalState({ type: 'method', id: 3, status: 'pending' }), '');
  assert.equal(proposalState({ type: 'method', id: 3, status: 'accepted' }), 'accepted');
  assert.equal(proposalState({ type: 'method', id: 3, status: 'rejected' }), 'rejected');
  assert.equal(proposalState({ type: 'method', id: 3, status: 'expired' }), 'closed');
});
