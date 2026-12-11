import { test } from 'node:test';
import assert from 'node:assert/strict';
import { navItems, pick, moreItems, activeKey, moreActive, isWide, isFocus, TOP_KEYS, TAB_KEYS } from './nav.js';
import { parse } from './router.js';

const brand = { features: { coach: 'Lingora Coach' } };
const items = navItems(brand);

test('mỗi mục có khoá riêng, đường dẫn mở đúng màn của mục đó', () => {
  const keys = items.map((i) => i.key);
  assert.equal(new Set(keys).size, keys.length);
  for (const i of items) {
    assert.ok(i.routes.includes(parse(i.href).name), `${i.key}: ${i.href} mở màn ${parse(i.href).name}`);
  }
});

test('một tên màn chỉ thuộc tối đa một mục', () => {
  const all = items.flatMap((i) => i.routes);
  assert.equal(new Set(all).size, all.length);
});

test('tên Coach lấy từ brand.json', () => {
  assert.equal(items.find((i) => i.key === 'coach').label, 'Lingora Coach');
});

test('thanh trên đầu: Hôm nay và Ôn tập đứng đầu; mọi mục khác nằm trong “Thêm” của laptop', () => {
  assert.deepEqual(
    pick(items, TOP_KEYS).map((i) => i.label),
    ['Hôm nay', 'Ôn tập', 'Bài học', 'Ngữ pháp', 'Lộ trình', 'Tiến bộ'],
  );
  const more = moreItems(items, TOP_KEYS);
  assert.equal(TOP_KEYS.length + more.length, items.length);
  assert.deepEqual(
    more.map((i) => i.key),
    ['documents', 'reading', 'profile', 'coach', 'science', 'sources'],
  );
  assert.equal(moreActive(items, 'ai', TOP_KEYS), true);
  assert.equal(moreActive(items, 'grammar-item', TOP_KEYS), false);
});

test('“Phương pháp học” nằm trong “Thêm”, mở #/science và giữ mục sáng kể cả khi có mỏ neo', () => {
  const sci = items.find((i) => i.key === 'science');
  assert.equal(sci.label, 'Phương pháp học');
  assert.equal(sci.href, '#/science');
  assert.ok(!TOP_KEYS.includes('science') && !TAB_KEYS.includes('science'));
  assert.ok(moreItems(items).some((i) => i.key === 'science'));
  assert.ok(moreItems(items, TOP_KEYS).some((i) => i.key === 'science'));
  assert.deepEqual(parse('#/science'), { name: 'science', anchor: '' });
  assert.deepEqual(parse('#/science#five-minute-rule'), { name: 'science', anchor: 'five-minute-rule' });
  assert.equal(activeKey(items, parse('#/science#spaced-repetition').name), 'science');
  assert.equal(moreActive(items, 'science'), true);
  assert.equal(moreActive(items, 'science', TOP_KEYS), true);
  assert.equal(isWide('science'), true);
  // Mỏ neo không làm hỏng các đường dẫn khác.
  assert.deepEqual(parse('#/review#x'), { name: 'review' });
  assert.deepEqual(parse('#/lesson/3'), { name: 'lesson', id: 3 });
});

test('thanh tab có 4 mục chính, mỗi mục có icon; “Thêm” chứa mọi mục còn lại', () => {
  const tabs = pick(items, TAB_KEYS);
  assert.deepEqual(
    tabs.map((i) => i.label),
    ['Hôm nay', 'Ôn tập', 'Bài học', 'Lộ trình'],
  );
  assert.ok(tabs.every((i) => i.icon));
  const more = moreItems(items);
  assert.equal(tabs.length + more.length, items.length);
  assert.ok(more.every((i) => !TAB_KEYS.includes(i.key)));
  // Mọi mục của thanh trên đầu đều tới được trên điện thoại (qua tab hoặc «Thêm»).
  for (const k of TOP_KEYS) assert.ok([...tabs, ...more].some((i) => i.key === k), k);
});

test('mục đang sáng theo màn hiện tại, kể cả màn con', () => {
  assert.equal(activeKey(items, parse('#/lesson/3').name), 'lessons');
  assert.equal(activeKey(items, parse('#/grammar/12').name), 'grammar');
  assert.equal(activeKey(items, parse('#/document/4').name), 'documents');
  assert.equal(activeKey(items, parse('#/onboarding').name), 'roadmap');
  assert.equal(activeKey(items, parse('#/ai/failed').name), 'coach');
  // Coach đợt 6: phần kỹ thuật tách sang Quản trị AI; đường dẫn lọc cũ mở màn đó, mục Coach vẫn sáng.
  assert.deepEqual(parse('#/ai/failed'), { name: 'ai-admin', status: 'failed' });
  assert.deepEqual(parse('#/ai-admin'), { name: 'ai-admin', status: '' });
  assert.deepEqual(parse('#/ai-admin/bogus'), { name: 'ai-admin', status: '' });
  assert.deepEqual(parse('#/ai'), { name: 'ai' });
  assert.deepEqual(parse('#/coach'), { name: 'ai' });
  assert.equal(activeKey(items, 'ai-admin'), 'coach');
  assert.equal(activeKey(items, parse('#/quick').name), 'home');
  assert.equal(activeKey(items, parse('').name), 'home');
  assert.equal(activeKey(items, parse('#/kanji/学').name), null);
});

test('nút “Thêm” sáng khi màn hiện tại thuộc “Thêm”, không sáng ở tab chính hay màn không thuộc mục nào', () => {
  assert.equal(moreActive(items, 'grammar-item'), true);
  assert.equal(moreActive(items, 'ai'), true);
  assert.equal(moreActive(items, 'review'), false);
  assert.equal(moreActive(items, 'home'), false);
  assert.equal(moreActive(items, 'kanji'), false);
});

test('màn Dashboard và Library dùng bố cục rộng; màn đang học (Focus) và biểu mẫu giữ một cột', () => {
  for (const r of ['home', 'progress', 'roadmap', 'lessons', 'grammar', 'grammar-item', 'kanji', 'component', 'sources', 'ai', 'science']) {
    assert.equal(isWide(r), true, r);
  }
  for (const r of ['review', 'quick', 'lesson', 'onboarding', 'reading', 'document']) {
    assert.equal(isWide(r), false, r);
  }
});

test('chế độ tập trung chỉ ở màn đang học', () => {
  assert.equal(isFocus('review'), true);
  assert.equal(isFocus('quick'), true);
  for (const r of ['home', 'roadmap', 'reading', 'lessons', 'kanji']) assert.equal(isFocus(r), false, r);
});
