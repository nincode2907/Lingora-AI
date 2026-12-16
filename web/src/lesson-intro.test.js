import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BRIDGE_TITLE, bridgeOf, curriculumOf, focusOf, introBatch, introOf, knowledgeSummary, labelOf, shortMeaning, stageLabel } from './lesson-intro.js';
import { ReviewSession } from './review-session.js';

const word = (id, extra = {}) => ({
  card_id: id * 10,
  item_id: id,
  skill: 'meaning',
  mode: 'new',
  word: { written: `語${id}`, reading: `よみ${id}`, meanings: ['word'], meanings_vi: { value: [`nghĩa ${id}`] }, examples: [] },
  ...extra,
});
const kanji = (id) => ({
  card_id: id * 10,
  item_id: id,
  skill: 'kanji',
  mode: 'new',
  kanji: {
    literal: '人',
    han_viet: ['nhân'],
    han_viet_verified: true,
    meanings: ['person'],
    on: ['ジン', 'ニン'],
    kun: ['ひと'],
    words: [
      { id: 1, written: '日本人', reading: 'にほんじん', meaning: 'người Nhật', kanji_reading: 'じん' },
      { id: 2, written: '一人', reading: 'ひとり', meaning: 'một người', kanji_reading: null },
    ],
  },
});

test('lô giới thiệu: thẻ mới liền nhau cùng loại, mỗi mục một lần, tối đa 4', () => {
  const cards = [word(1), word(1, { card_id: 11, skill: 'reading' }), word(2), word(3), word(4), word(5), kanji(9)];
  assert.deepEqual(introBatch(cards, new Set()).map((c) => c.item_id), [1, 2, 3, 4]);
  assert.deepEqual(introBatch(cards, new Set([1])), [], 'thẻ đầu đã giới thiệu: vào luyện');
  assert.deepEqual(introBatch([{ ...word(1), mode: 'review' }, word(2)], new Set()), [], 'thẻ ôn không giới thiệu');
  assert.deepEqual(introBatch([word(1), kanji(9)], new Set()).map((c) => c.item_id), [1], 'không trộn loại trong một lô');
});

test('trang giới thiệu: từ, chữ Hán (học cách đọc qua từ), ngữ pháp (bài giảng hoặc giải thích)', () => {
  const w = introOf(word(1));
  assert.equal(w.head, '語1');
  assert.equal(w.meaning.text, 'nghĩa 1');
  const k = introOf(kanji(9));
  assert.equal(k.hanViet, 'nhân');
  assert.equal(k.meaning.provisional, true);
  assert.equal(k.words.length, 2);
  assert.equal(k.manyReadings, true);
  const g = introOf({ item_id: 5, mode: 'new', grammar: { pattern: '～が', gloss_vi: { value: 'đánh dấu chủ ngữ' }, explanation_vi: { value: 'Giải thích.' } } });
  assert.equal(g.meaning.text, 'đánh dấu chủ ngữ');
  assert.equal(g.lesson, null);
  assert.equal(g.explanation, 'Giải thích.');
  const withLesson = introOf({ item_id: 5, mode: 'new', grammar: { pattern: '～が' }, lesson: { blocks: [{ type: 'core', text_vi: 'x' }] } });
  assert.equal(withLesson.lesson.blocks.length, 1);
});

test('tên giai đoạn và nhãn mục', () => {
  assert.equal(stageLabel(word(1), true), 'Kiến thức mới · Từ vựng');
  assert.equal(stageLabel(kanji(9)), 'Luyện kiến thức mới · Chữ Hán');
  assert.equal(stageLabel({ ...word(1), mode: 'intervene' }), 'Củng cố cùng Coach');
  assert.equal(stageLabel({ ...word(1), mode: 'review' }), 'Ôn lại');
  assert.deepEqual(labelOf(kanji(9)), { kind: 'kanji', item_id: 9, text: '人', reading: 'nhân', meaning: 'person' });
});

test('phiên học: giới thiệu trước, hết lô mới tính giờ và hỏi; tổng kết ghi mục mới và câu can thiệp tự làm đúng', async () => {
  let t = 0;
  const cards = [word(1), word(2), { ...word(3), mode: 'intervene', intervene: { skill: 'reading' }, exercise: { type: 'choice', options: ['a'] } }];
  const api = {
    queue: async () => ({ cards: cards.splice(0), next_due: null }),
    answer: async () => ({ correct: true }),
  };
  const s = new ReviewSession({ api, perf: () => t });
  await s.load();
  assert.equal(s.intro.total, 2);
  assert.equal(s.intro.card.item_id, 1);
  t = 5000;
  s.introNext();
  assert.equal(s.intro.card.item_id, 2);
  t = 9000;
  s.introNext();
  assert.equal(s.intro, null);
  assert.equal(s.shownPerf, 9000, 'giờ trả lời tính từ lúc hết phần giới thiệu');
  s.flip();
  await s.grade('good');
  assert.equal(s.intro, null, 'mục 2 đã giới thiệu: không lặp lại');
  s.flip();
  await s.grade('again');
  await s.choose('a');
  const sum = knowledgeSummary(s.log);
  assert.deepEqual(sum.groups.map((g) => [g.kind, g.items.length]), [['word', 2]]);
  assert.deepEqual(sum.fixed.map((x) => [x.item_id, x.skill]), [[3, 'cách đọc']]);
});

test('bỏ phần giới thiệu: vào luyện ngay', async () => {
  const api = { queue: async () => ({ cards: [word(1), word(2)], next_due: null }) };
  const s = new ReviewSession({ api, perf: () => 0 });
  await s.load();
  s.introSkipAll();
  assert.equal(s.intro, null);
  assert.equal(s.current.item_id, 1);
});

test('giáo trình hôm nay: gom theo loại, tiêu đề theo mẫu ngữ pháp', () => {
  const today = {
    picks: [
      { item_id: 1, kind: 'word', text: '大人', reading: 'おとな', meaning: 'người lớn' },
      { item_id: 2, kind: 'kanji', text: '人', meaning: 'người' },
      { item_id: 3, kind: 'grammar', text: '～が', meaning: 'đánh dấu chủ ngữ' },
    ],
  };
  const c = curriculumOf(today);
  assert.deepEqual(c.groups.map((g) => g.kind), ['grammar', 'kanji', 'word']);
  assert.equal(c.title, 'Hôm nay mình học mẫu ～が');
  assert.equal(c.counts, '1 mẫu ngữ pháp, 1 chữ Hán, 1 từ');
  assert.equal(curriculumOf({ picks: [today.picks[0]] }).title, 'Hôm nay mình học 1 từ');
  assert.equal(curriculumOf({ picks: [] }), null);
});

test('giáo trình hôm nay: đầu nhóm có số lượng, mẫu bỏ ghi chú, nghĩa gọn', () => {
  const c = curriculumOf({
    picks: [
      { item_id: 3, kind: 'grammar', text: '〜に（đối tượng gián tiếp）', meaning: 'đến; cho (người nhận)' },
      { item_id: 4, kind: 'word', text: '出す', reading: 'だす', meaning: 'lấy ra; mang ra; nộp' },
      { item_id: 5, kind: 'word', text: '本', reading: 'ほん', meaning: 'sách' },
    ],
  });
  assert.deepEqual(c.groups.map((g) => g.heading), ['Ngữ pháp · 1 mẫu', 'Từ vựng · 2 từ']);
  assert.equal(c.groups[0].items[0].main, '〜に');
  assert.equal(c.title, 'Hôm nay mình học mẫu 〜に');
  assert.equal(c.groups[1].items[0].short, 'Lấy ra, mang ra');
  assert.equal(shortMeaning(''), '');
  assert.equal(shortMeaning('đến; cho (người nhận)'), 'Đến, cho (người nhận)');
});

test('trang giới thiệu: chỉ đo lúc app đang hiện, gửi máy chủ, ghi riêng lần bỏ qua', async () => {
  let t = 0;
  const sent = [];
  const api = {
    queue: async () => ({ cards: [word(1), word(2), word(3)], next_due: null }),
    intro: async (id, ms, skipped) => sent.push([id, ms, skipped]),
  };
  const s = new ReviewSession({ api, perf: () => t });
  await s.load();
  assert.equal(s.intro.card.item_id, 1);
  t = 5000;
  s.setHidden(true); // chuyển tab 60 giây: không tính
  t = 65000;
  s.setHidden(false);
  t = 72000;
  s.introNext();
  t = 80000;
  s.introSkipAll();
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(sent, [
    [1, 12000, false],
    [2, 8000, true],
  ]);
  assert.equal(s.countedMs, 20000);
});

test('thẻ kết nối: mục đã biết trước, mục đang học cuối, câu ví dụ có cách đọc khi có chữ Hán', () => {
  const card = word(11, {
    bridge: {
      plan_id: 3,
      version: 1,
      title: 'Từ xem đến cho xem',
      text: 'に đánh dấu người được cho xem.',
      items: [
        { id: 20, kind: 'word', text: '見る', reading: 'みる', meaning: 'nhìn; xem; ngắm', current: false },
        { id: 11, kind: 'word', text: '見せる', reading: 'みせる', meaning: 'cho xem', current: true },
      ],
      anchor: { ja: '友達に本を見せます。', kana: 'ともだちにほんをみせます。', vi: 'Tôi cho bạn xem sách.', ai_filled: true },
    },
  });
  const b = bridgeOf(card);
  assert.equal(b.title, 'Từ xem đến cho xem');
  assert.deepEqual(b.items.map((i) => [i.text, i.reading, i.meaning, i.current]), [
    ['見る', 'みる', 'Nhìn, xem', false],
    ['見せる', 'みせる', 'Cho xem', true],
  ]);
  assert.equal(b.anchor.kana, 'ともだちにほんをみせます。');
  assert.equal(b.anchor.aiFilled, true);
  // Câu toàn kana thì không lặp dòng cách đọc; bản cũ không có tên thì dùng đầu đề chung.
  card.bridge.anchor.ja = 'ともだちにほんをみせます。';
  card.bridge.title = null;
  assert.equal(bridgeOf(card).anchor.kana, '');
  assert.equal(bridgeOf(card).title, BRIDGE_TITLE);
  // Không đủ hai mục, hoặc không có kế hoạch: không có thẻ kết nối.
  // Không có `layout` (bản cũ) thì hiện như cùng ngữ cảnh; cùng chữ Hán thì kèm chữ chung.
  assert.equal(bridgeOf(card).layout, 'context');
  const same = bridgeOf({ ...card, bridge: { ...card.bridge, layout: 'same_kanji', shared: '出' } });
  assert.equal(same.layoutLabel, 'Cùng chữ Hán');
  assert.equal(same.shared, '出');
  assert.equal(bridgeOf({ ...card, bridge: { ...card.bridge, layout: 'lạ' } }).layout, 'context');
  assert.equal(bridgeOf(word(1)), null);
  assert.equal(bridgeOf(word(1, { bridge: { items: [{ id: 1, kind: 'word', text: 'x' }] } })), null);
});

test('mục tiêu hôm nay lấy từ điểm giảng máy chủ chọn, không phải mục tiêu cả Unit', () => {
  assert.equal(focusOf({ focus: [] }), null);
  assert.equal(focusOf(null), null);
  const f = focusOf({
    focus: [
      { plan_id: 1, unit_title: 'Đồ vật và hành động', title: 'Từ xem đến cho xem', text: 'に đánh dấu người được cho xem.' },
      { plan_id: 1, unit_title: 'Đồ vật và hành động', title: null, text: 'に sau nơi chốn chỉ nơi đến.' },
    ],
  });
  assert.equal(f.unit, 'Đồ vật và hành động');
  assert.deepEqual(f.lines.map((l) => l.title), ['Từ xem đến cho xem', '']);
  const c = curriculumOf({ picks: [{ item_id: 1, kind: 'word', text: '見せる', meaning: 'cho xem' }], focus: [] });
  assert.equal(c.focus, null);
});

test('từ chưa soạn xong: dùng nghĩa dịch nhanh tiếng Việt, không hiện tiếng Anh', () => {
  const it = introOf({ item_id: 9, mode: 'new', word: { written: '大切', reading: 'たいせつ', meanings: ['important'], gloss_vi: { value: 'quan trọng', origin: 'ai' } } });
  assert.equal(it.meaning.main, 'quan trọng');
  assert.equal(it.meaning.provisional, false);
});
