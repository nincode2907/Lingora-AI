import test from 'node:test';
import assert from 'node:assert/strict';
import { describeTarget, pickTarget, restoreStep, sameScreen } from './back-nav.js';

// Phần tử giả: đủ `tagName`, `getAttribute('href')` và `textContent`.
const el = (tag, href, text) => ({
  tagName: tag.toUpperCase(),
  textContent: text,
  getAttribute: (n) => (n === 'href' ? href : null),
});

test('mô tả nút vừa bấm: href, chữ và thứ tự giữa các nút giống nhau', () => {
  const a = el('a', '#/kanji/本', ' 本  BẢN Sách ');
  const b = el('a', '#/kanji/本', '本 BẢN Sách');
  const all = [el('a', '#/review', 'Ôn'), a, b];
  assert.deepEqual(describeTarget(b, all), { tag: 'a', href: '#/kanji/本', text: '本 BẢN Sách', nth: 1 });
  assert.equal(describeTarget(a, all).nth, 0);
});

test('tìm lại nút: khớp cả chữ trước, chữ đổi thì theo href, nút không href thì chỉ theo chữ', () => {
  const x = el('a', '#/review', 'Ôn thẻ đến hạn 5 thẻ');
  const y = el('a', '#/quick', 'Ôn nhanh');
  assert.equal(pickTarget({ tag: 'a', href: '#/review', text: 'Ôn thẻ đến hạn 5 thẻ', nth: 0 }, [y, x]), x);
  // Số thẻ vừa cập nhật: chữ khác, href vẫn khớp.
  assert.equal(pickTarget({ tag: 'a', href: '#/review', text: 'Ôn thẻ đến hạn 3 thẻ', nth: 0 }, [y, x]), x);
  const btn = el('button', null, 'Xem thêm');
  assert.equal(pickTarget({ tag: 'button', href: '', text: 'Xem thêm', nth: 0 }, [btn]), btn);
  assert.equal(pickTarget({ tag: 'button', href: '', text: 'Khác', nth: 0 }, [btn]), null);
  assert.equal(pickTarget(null, [btn]), null);
});

test('khôi phục: đặt nút về đúng vị trí cũ trên màn và nháy', () => {
  // Lúc bấm nút nằm ở top 300 khi cuộn 1000; giờ màn mới dựng, cuộn 0, nút ở top 1300.
  const entry = { y: 1000, top: 300, target: { tag: 'a', href: '#/x', text: 'x', nth: 0 } };
  assert.deepEqual(restoreStep({ entry, found: 1300, scrollY: 0, maxY: 5000, timedOut: false }), { y: 1000, done: true, spot: true });
});

test('khôi phục: màn chưa đủ dài thì chờ, hết giờ thì cuộn xa nhất có thể', () => {
  const entry = { y: 1000, top: 300, target: { tag: 'a', href: '#/x', text: 'x', nth: 0 } };
  assert.deepEqual(restoreStep({ entry, found: 1300, scrollY: 0, maxY: 400, timedOut: false }), { y: null, done: false, spot: false });
  assert.deepEqual(restoreStep({ entry, found: 1300, scrollY: 0, maxY: 400, timedOut: true }), { y: 400, done: true, spot: true });
  // Chưa thấy nút: chờ; hết giờ thì về vị trí cuộn cũ (trong giới hạn).
  assert.deepEqual(restoreStep({ entry, found: null, scrollY: 0, maxY: 5000, timedOut: false }), { y: null, done: false, spot: false });
  assert.deepEqual(restoreStep({ entry, found: null, scrollY: 0, maxY: 5000, timedOut: true }), { y: 1000, done: true, spot: false });
});

test('khôi phục: không bấm nút nào (về bằng Back sau khi cuộn) thì về vị trí cuộn cũ', () => {
  assert.deepEqual(restoreStep({ entry: { y: 640 }, found: null, scrollY: 0, maxY: 2000, timedOut: false }), { y: 640, done: true, spot: false });
  assert.deepEqual(restoreStep({ entry: { y: 640 }, found: null, scrollY: 0, maxY: 100, timedOut: false }), { y: null, done: false, spot: false });
});

test('sameScreen: nút quay về chỉ dùng history.back khi mục trước đúng là màn đó', () => {
  assert.equal(sameScreen('#/grammar', '#/grammar'), true);
  assert.equal(sameScreen('#/grammar?level=5&q=に', '#/grammar'), true);
  assert.equal(sameScreen('#/grammar/', '#/grammar'), true);
  assert.equal(sameScreen('#/grammar/21656', '#/grammar'), false);
  assert.equal(sameScreen('#/today', '#/grammar'), false);
  assert.equal(sameScreen('', '#/grammar'), false);
  assert.equal(sameScreen(null, '#/grammar'), false);
});
