// Quay lại đúng chỗ: mỗi mục lịch sử (một lần đổi hash) được gắn một mã trong `history.state`; app nhớ vị
// trí cuộn và nút/liên kết vừa bấm của từng mục. Bấm Back (hay Forward) thì cuộn về đúng chỗ cũ, đặt nút
// vừa bấm vào lại đúng vị trí trên màn và nháy nhẹ nó một lần (`.nav-spot` trong app.css) để sếp biết
// mình vừa bấm gì. Mở màn mới (bấm liên kết) thì vẫn lên đầu trang như trước.
//
// Phần thuần (`describeTarget`, `pickTarget`, `restoreStep`) không chạm DOM thật để test bằng `node --test`.

const STATE_KEY = 'lgNav';
const STORE_KEY = 'lingora:nav';
/** Màn mở lại còn chờ dữ liệu thì thử tiếp tối đa chừng này rồi thôi. */
export const RESTORE_MS = 2500;
/** Tối đa bao nhiêu mục lịch sử được nhớ (mục cũ nhất bị bỏ). */
const MAX_ENTRIES = 60;

const norm = (t) => String(t ?? '').replace(/\s+/g, ' ').trim().slice(0, 80);

/**
 * Mô tả một nút/liên kết để tìm lại sau khi màn được dựng lại: loại thẻ, href, chữ và thứ tự giữa các
 * phần tử cùng loại, cùng href, cùng chữ. `all`: các phần tử cùng loại trong vùng nội dung.
 */
export function describeTarget(el, all) {
  const tag = el.tagName.toLowerCase();
  const href = el.getAttribute('href') ?? '';
  const text = norm(el.textContent);
  const same = all.filter((x) => (x.getAttribute('href') ?? '') === href && norm(x.textContent) === text);
  return { tag, href, text, nth: Math.max(0, same.indexOf(el)) };
}

/**
 * Tìm lại phần tử theo mô tả: khớp cả href lẫn chữ trước, chữ đổi (số đếm vừa cập nhật) thì khớp theo
 * href; nút không có href thì chỉ khớp theo chữ.
 */
export function pickTarget(desc, all) {
  if (!desc) return null;
  const href = (x) => x.getAttribute('href') ?? '';
  const exact = all.filter((x) => href(x) === desc.href && norm(x.textContent) === desc.text);
  if (exact.length) return exact[desc.nth] ?? exact[0];
  if (!desc.href) return null;
  const byHref = all.filter((x) => href(x) === desc.href);
  return byHref[desc.nth] ?? byHref[0] ?? null;
}

/**
 * Một bước khôi phục. `found`: vị trí (getBoundingClientRect().top) của nút tìm lại được, hoặc `null`.
 * Trả `{ y, done, spot }`: cuộn tới `y` (hay `null`: chưa cuộn), `done`: dừng thử, `spot`: nháy nút.
 */
export function restoreStep({ entry, found, scrollY, maxY, timedOut }) {
  const clamp = (y) => Math.max(0, Math.min(y, Math.max(0, maxY)));
  if (found != null && Number.isFinite(entry.top)) {
    const y = scrollY + found - entry.top;
    // Màn chưa đủ dài (dữ liệu còn đang tải) thì chờ thêm, trừ khi đã hết giờ.
    if (y <= maxY + 1 || timedOut) return { y: clamp(y), done: true, spot: true };
    return { y: null, done: false, spot: false };
  }
  const y = entry.y ?? 0;
  if (!entry.target && y <= maxY + 1) return { y: clamp(y), done: true, spot: false };
  if (timedOut) return { y: clamp(y), done: true, spot: false };
  return { y: null, done: false, spot: false };
}

// ---------------------------------------------------------------------------------------------
// Phần chạy trong trình duyệt.

let entries = new Map();
let current = null;
let seq = 0;
let token = 0;

function save() {
  try {
    const list = [...entries].slice(-MAX_ENTRIES);
    entries = new Map(list);
    sessionStorage.setItem(STORE_KEY, JSON.stringify(list));
  } catch {
    // Không lưu được (chế độ riêng tư): vẫn nhớ trong bộ nhớ.
  }
}

function load() {
  try {
    entries = new Map(JSON.parse(sessionStorage.getItem(STORE_KEY) ?? '[]'));
  } catch {
    entries = new Map();
  }
}

const newId = () => `${Date.now().toString(36)}-${(seq++).toString(36)}`;

function stamp() {
  const id = history.state?.[STATE_KEY];
  if (id) return id;
  const fresh = newId();
  history.replaceState({ ...(history.state ?? {}), [STATE_KEY]: fresh }, '');
  return fresh;
}

function candidates(root, tag) {
  return root ? [...root.querySelectorAll(tag === 'a' ? 'a[href]' : tag)] : [];
}

function spotlight(el) {
  el.classList.remove('nav-spot');
  // Đọc lại kích thước để trình duyệt chạy lại hiệu ứng nếu nút vừa được nháy.
  void el.offsetWidth;
  el.classList.add('nav-spot');
  const off = () => el.classList.remove('nav-spot');
  el.addEventListener('animationend', off, { once: true });
  setTimeout(off, 2000);
}

/**
 * Bắt đầu theo dõi. `rootOf()`: vùng nội dung (thẻ `main`) để tìm nút. Gọi một lần khi app mở; trả hàm gỡ.
 */
export function initBackNav(rootOf) {
  if ('scrollRestoration' in history) history.scrollRestoration = 'manual';
  load();
  current = stamp();
  if (!entries.has(current)) entries.set(current, { y: 0, hash: location.hash });

  let frame = 0;
  const onScroll = () => {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      const e = entries.get(current);
      if (e) e.y = Math.round(window.scrollY);
    });
  };
  const onClick = (ev) => {
    const root = rootOf();
    const el = ev.target instanceof Element ? ev.target.closest('a[href], button') : null;
    if (!root || !el || !root.contains(el)) return;
    const tag = el.tagName.toLowerCase();
    const e = entries.get(current) ?? {};
    e.target = describeTarget(el, candidates(root, tag));
    e.top = Math.round(el.getBoundingClientRect().top);
    e.y = Math.round(window.scrollY);
    entries.set(current, e);
    save();
  };
  // Sếp tự cuộn hay bấm phím trong lúc app đang khôi phục thì thôi, không giành cuộn.
  const stop = () => token++;
  window.addEventListener('scroll', onScroll, { passive: true });
  document.addEventListener('click', onClick, true);
  window.addEventListener('wheel', stop, { passive: true });
  window.addEventListener('touchstart', stop, { passive: true });
  window.addEventListener('pagehide', save);
  return () => {
    window.removeEventListener('scroll', onScroll);
    document.removeEventListener('click', onClick, true);
    window.removeEventListener('wheel', stop);
    window.removeEventListener('touchstart', stop);
    window.removeEventListener('pagehide', save);
  };
}

/**
 * Gọi ngay sau khi màn mới đã dựng (trong `applyRoute`). Mục lịch sử đã biết (Back/Forward) thì khôi
 * phục chỗ cũ và trả `true`; mục mới thì lên đầu trang và trả `false`.
 */
export function onRouteChanged(rootOf) {
  const known = history.state?.[STATE_KEY];
  const mine = ++token;
  if (known && entries.has(known) && known !== current) {
    current = known;
    const entry = entries.get(known);
    const started = performance.now();
    const attempt = () => {
      if (mine !== token) return;
      const root = rootOf();
      const el = entry.target ? pickTarget(entry.target, candidates(root, entry.target.tag)) : null;
      const step = restoreStep({
        entry,
        found: el ? el.getBoundingClientRect().top : null,
        scrollY: window.scrollY,
        maxY: document.documentElement.scrollHeight - window.innerHeight,
        timedOut: performance.now() - started > RESTORE_MS,
      });
      if (step.y != null) window.scrollTo(0, step.y);
      if (step.spot && el) spotlight(el);
      if (!step.done) requestAnimationFrame(attempt);
    };
    attempt();
    return true;
  }
  const from = entries.get(current)?.hash ?? null;
  current = known ?? stamp();
  entries.set(current, { y: 0, hash: location.hash, from });
  save();
  window.scrollTo(0, 0);
  return false;
}

/**
 * Nút “‹ Danh sách” trong màn: mục lịch sử ngay trước là màn `target` (ví dụ '#/grammar', kể cả có bộ lọc
 * sau dấu ?) thì quay lại bằng `history.back()` để về đúng chỗ cuộn và nháy nút vừa bấm, giống nút Back;
 * không thì mở `target` như một trang mới. Dùng trong `onclick` của thẻ `a`: trả `true` khi đã xử lý.
 */
export function backTo(target, ev) {
  const from = entries.get(current)?.from ?? '';
  if (sameScreen(from, target)) {
    ev?.preventDefault();
    history.back();
    return true;
  }
  return false;
}

/** `from` là cùng màn với `target`: đúng đường dẫn, bỏ qua phần truy vấn (`?...`). */
export function sameScreen(from, target) {
  const path = (h) => String(h ?? '').split('?')[0].replace(/\/$/, '');
  return !!from && path(from) === path(target);
}
