#!/usr/bin/env node
// Chạy bộ tình huống nghiệm thu Chat với Coach (scripts/coach-chat-cases.json) trên một app đang chạy
// có nối codex-server thật, rồi ghi báo cáo: nguồn lời đáp (AI hay code), loại, số từ, căn cứ, khối,
// phương pháp, đề xuất, công cụ theo vòng và độ trễ từng bước AI (để quyết có cần tối ưu không).
//
// Chỉ chạy trên bản xem thử (sh scripts/preview.sh), không chạy trên data/ thật: mỗi câu ghi lượt chat
// và có thể ghi nhận định, đề xuất chờ duyệt. Mỗi câu gọi AI hai tới ba lần.
//
//   node scripts/coach-chat-cases.mjs [--api http://127.0.0.1:16281] [--only id1,id2] [--out báo-cáo.json]
//                                     [--answer-model gpt-6-luna --answer-reasoning medium]
//
// --answer-model / --answer-reasoning: tạm đổi model của bước viết lời đáp (coach_chat_answer) để chạy
// cùng bộ câu với Luna và Sol rồi so; chạy xong trả lại cài đặt cũ.
//
// Không cần gói npm (Node 18+). Thoát mã 1 nếu có tình huống không đạt phần kiểm tự động.

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 && args[i + 1] ? args[i + 1] : def;
};
const API = opt('api', 'http://127.0.0.1:16281').replace(/\/$/, '') + '/api';
const ONLY = opt('only', '')
  .split(',')
  .map((s) => s.trim())
  .filter(Boolean);
const OUT = opt('out', '');
const ANSWER_MODEL = opt('answer-model', '');
const ANSWER_REASONING = opt('answer-reasoning', '');
const TIMEOUT_MS = 8 * 60 * 1000;

async function call(method, path, body) {
  const res = await fetch(API + path, {
    method,
    headers: body ? { 'content-type': 'application/json' } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(`${method} ${path}: ${res.status} ${JSON.stringify(data)}`);
  return data;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const words = (t) => (t ?? '').trim().split(/\s+/).filter(Boolean).length;

async function waitDone(id) {
  const start = Date.now();
  for (;;) {
    const { turn } = await call('GET', `/coach/chat/turns/${id}`);
    if (turn.status !== 'pending') return turn;
    if (Date.now() - start > TIMEOUT_MS) throw new Error(`lượt ${id} chờ quá ${TIMEOUT_MS / 1000} giây`);
    await sleep(1000);
  }
}

function check(expect = {}, turn, goalBefore, goalAfter) {
  const a = turn.answer ?? {};
  const problems = [];
  if (expect.source && turn.source !== expect.source) problems.push(`nguồn ${turn.source}, cần ${expect.source}`);
  if (expect.kinds && !expect.kinds.includes(a.kind)) problems.push(`loại ${a.kind}, cần một trong ${expect.kinds.join('/')}`);
  if (expect.max_words && words(a.text) > expect.max_words) problems.push(`${words(a.text)} từ > ${expect.max_words}`);
  if (expect.min_evidence && (a.evidence?.length ?? 0) < expect.min_evidence) problems.push(`chỉ ${a.evidence?.length ?? 0} căn cứ`);
  if (expect.has_block && !(a.blocks ?? []).some((b) => b.kind === expect.has_block)) problems.push(`thiếu khối ${expect.has_block}`);
  if (expect.proposal && a.proposal?.type !== expect.proposal) problems.push(`thiếu đề xuất ${expect.proposal}`);
  for (const bad of expect.must_not ?? []) {
    if ((a.text ?? '').toLowerCase().includes(bad.toLowerCase())) problems.push(`có cụm cấm “${bad}”`);
  }
  if (expect.tools_any && !turn.tools.some((t) => expect.tools_any.includes(t.name))) {
    problems.push(`không chạy công cụ nào trong ${expect.tools_any.join(', ')}`);
  }
  if (expect.goal_unchanged && goalBefore !== goalAfter) problems.push(`số phút đã đổi ${goalBefore} → ${goalAfter} khi chưa duyệt`);
  return problems;
}

const minutesNow = async () => (await call('GET', '/goal')).goal?.minutes_per_day ?? null;

const cases = JSON.parse(readFileSync(join(here, 'coach-chat-cases.json'), 'utf8')).cases.filter(
  (c) => !ONLY.length || ONLY.includes(c.id),
);
const thread0 = await call('GET', '/coach/chat?screen=home');
if (thread0.ai_enabled === false) {
  console.error('App chưa nối codex-server (ai_enabled = false): bộ này dành cho AI thật.');
  process.exit(2);
}

// Tạm đổi model của bước viết lời đáp; trả lại ở cuối (kể cả khi lỗi).
let restore = null;
if (ANSWER_MODEL || ANSWER_REASONING) {
  const { settings } = await call('GET', '/ai/settings');
  restore = structuredClone(settings);
  const kind = 'coach_chat_answer';
  const others = (settings.overrides ?? []).filter((o) => o.kind !== kind);
  const cur = (settings.overrides ?? []).find((o) => o.kind === kind) ?? {};
  const next = { kind, reasoning: ANSWER_REASONING || cur.reasoning || settings.reasoning };
  if (ANSWER_MODEL || cur.model) next.model = ANSWER_MODEL || cur.model;
  await call('PUT', '/ai/settings', { ...settings, overrides: [...others, next] });
  console.log(`Bước viết lời đáp chạy bằng ${next.model ?? settings.model} / ${next.reasoning}.`);
}

// Mẫu ngữ pháp đang mở (trường grammar): tìm id trong kho theo đúng mẫu.
let grammarList = null;
async function grammarId(pattern) {
  grammarList ??= (await call('GET', '/grammar')).items ?? [];
  const hit = grammarList.find((g) => g.pattern === pattern) ?? grammarList.find((g) => g.pattern.includes(pattern));
  if (!hit) throw new Error(`không thấy mẫu ${pattern} trong kho`);
  return hit.id;
}

const report = [];
let failed = 0;
try {
for (const c of cases) {
  let threadId = null;
  const itemId = c.item_id ?? (c.grammar ? await grammarId(c.grammar) : undefined);
  for (const [i, t] of c.turns.entries()) {
    const goalBefore = await minutesNow();
    const t0 = Date.now();
    const body = { question: t.question, screen: c.screen, suggestion: t.suggestion, kanji: c.kanji, item_id: itemId };
    // Câu đầu của mỗi tình huống không gửi thread_id: máy chủ mở cuộc trò chuyện mới.
    if (threadId != null) body.thread_id = threadId;
    const { turn: asked } = await call('POST', '/coach/chat', body);
    threadId = asked.thread_id;
    const turn = asked.status === 'pending' ? await waitDone(asked.id) : asked;
    const wallMs = Date.now() - t0;
    const goalAfter = await minutesNow();
    const problems = check(t.expect, turn, goalBefore, goalAfter);
    if (problems.length) failed += 1;
    const a = turn.answer ?? {};
    const timing = turn.timing ?? {};
    const row = {
      case: c.id,
      step: i + 1,
      question: t.question,
      ok: problems.length === 0,
      problems,
      source: turn.source,
      kind: a.kind,
      words: words(a.text),
      evidence: a.evidence?.length ?? 0,
      blocks: (a.blocks ?? []).map((b) => b.kind),
      methods: (a.methods ?? []).map((m) => m.id),
      proposal: a.proposal?.type ?? null,
      tools: turn.tools.map((x) => `${x.name}@${x.round}`),
      rounds: Math.max(0, ...turn.tools.map((x) => x.round)),
      plan_ms: timing.plan?.ms ?? null,
      answer_ms: (timing.answer ?? []).map((x) => x.ms),
      models: [timing.plan?.model, ...(timing.answer ?? []).map((x) => x.model)].filter(Boolean),
      wall_ms: wallMs,
      text: a.text,
    };
    report.push(row);
    const mark = row.ok ? 'đạt ' : 'LỖI ';
    console.log(
      `${mark}${c.id}#${row.step}  ${row.source}/${row.kind}  ${row.words} từ  vòng ${row.rounds}  ` +
        `chọn ${row.plan_ms ?? '-'} ms, viết ${row.answer_ms.join('+') || '-'} ms, tổng ${wallMs} ms` +
        (problems.length ? `\n     ${problems.join('; ')}` : ''),
    );
  }
}
} finally {
  if (restore) {
    await call('PUT', '/ai/settings', restore);
    console.log('Đã trả lại cài đặt model.');
  }
}

// Tóm tắt độ trễ: chỉ tính lượt AI trả lời.
const ai = report.filter((r) => r.source === 'ai' && r.plan_ms != null);
const pct = (xs, p) => {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor((p / 100) * s.length))];
};
const sum = (xs) => xs.reduce((a, b) => a + b, 0);
const summary = {
  turns: report.length,
  failed,
  ai_turns: ai.length,
  second_round: ai.filter((r) => r.rounds >= 2).length,
  plan_ms: { p50: pct(ai.map((r) => r.plan_ms), 50), p90: pct(ai.map((r) => r.plan_ms), 90) },
  answer_ms: { p50: pct(ai.map((r) => sum(r.answer_ms)), 50), p90: pct(ai.map((r) => sum(r.answer_ms)), 90) },
  wall_ms: { p50: pct(ai.map((r) => r.wall_ms), 50), p90: pct(ai.map((r) => r.wall_ms), 90) },
};
console.log('\nTóm tắt:', JSON.stringify(summary));
if (OUT) {
  writeFileSync(
    OUT,
    JSON.stringify({ api: API, ran_at: new Date().toISOString(), answer_model: ANSWER_MODEL || null, answer_reasoning: ANSWER_REASONING || null, summary, report }, null, 2),
  );
  console.log(`Báo cáo: ${OUT}`);
}
process.exit(failed ? 1 : 0);
