import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ProbeSession } from './probe-session.js';

function fake(result) {
  const calls = [];
  return {
    calls,
    async probeAnswer(id, body) {
      calls.push({ id, body });
      if (result instanceof Error) throw result;
      return result;
    },
  };
}

test('trả lời gửi thời gian và session_id, rồi có kết quả', async () => {
  let t = 1000;
  const api = fake({ correct: false, expected: 'học sinh', reopened: true });
  const p = new ProbeSession({ probe: { id: 5, question: {} }, api, now: () => t, sessionId: () => 9 });
  assert.equal(p.pending, true);
  t = 4500;
  assert.equal(await p.answer('giáo viên'), true);
  assert.deepEqual(api.calls[0], { id: 5, body: { choice: 'giáo viên', response_ms: 3500, session_id: 9 } });
  assert.equal(p.pending, false);
  assert.equal(p.result.reopened, true);
});

test('“Không biết” gửi choice null; không gửi session_id khi không có buổi', async () => {
  const api = fake({ correct: false, expected: 'x', reopened: true });
  const p = new ProbeSession({ probe: { id: 1, question: {} }, api });
  await p.answer(null);
  assert.equal(api.calls[0].body.choice, null);
  assert.equal('session_id' in api.calls[0].body, false);
});

test('lỗi mạng giữ câu chờ để thử lại; 409 coi như xong', async () => {
  const p = new ProbeSession({ probe: { id: 1, question: {} }, api: fake(new Error('mất mạng')) });
  assert.equal(await p.answer('a'), false);
  assert.equal(p.error, 'mất mạng');
  assert.equal(p.pending, true);

  const conflict = Object.assign(new Error('đã trả lời'), { status: 409 });
  const q = new ProbeSession({ probe: { id: 2, question: {} }, api: fake(conflict) });
  assert.equal(await q.answer('a'), true);
  assert.equal(q.pending, false);
});

test('không có câu dò thì không chờ; bỏ qua thì không còn', async () => {
  assert.equal(new ProbeSession({ probe: null, api: fake({}) }).pending, false);
  const p = new ProbeSession({ probe: { id: 1, question: {} }, api: fake({}) });
  p.dismiss();
  assert.equal(p.pending, false);
});
