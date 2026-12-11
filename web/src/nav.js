// Danh sách mục điều hướng và bố cục của từng màn (dùng ở App.svelte, có test ở nav.test.js).
//
// Laptop (≥ 768px): thanh trên đầu có 6 mục hay dùng (TOP_KEYS), các mục còn lại trong menu «Thêm».
// Điện thoại: thanh tab ở đáy 4 mục chính và «Thêm» (TAB_KEYS); các mục còn lại nằm trong «Thêm».

// Nét vẽ icon 24×24 (chỉ dùng stroke), vẽ tay cho thanh tab; không dùng gói icon.
const ICONS = {
  home: 'M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z',
  review: 'M8 3h11a1 1 0 0 1 1 1v12M4 7h11a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1z',
  lessons: 'M4 4.5A1.5 1.5 0 0 1 5.5 3H20v15H5.5A1.5 1.5 0 0 0 4 19.5zM4 19.5A1.5 1.5 0 0 0 5.5 21H20',
  roadmap: 'M9 4 3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
};

/**
 * Mọi mục điều hướng. `routes`: các tên màn (router.js) làm mục này sáng lên.
 * brand: nội dung assets/brand/brand.json (tên «Lingora Coach» lấy từ đó, không gõ lại).
 */
export function navItems(brand) {
  return [
    { key: 'home', label: 'Hôm nay', href: '#/', routes: ['home', 'quick'], icon: ICONS.home },
    { key: 'review', label: 'Ôn tập', href: '#/review', routes: ['review'], icon: ICONS.review },
    { key: 'lessons', label: 'Bài học', href: '#/lessons', routes: ['lessons', 'lesson'], icon: ICONS.lessons },
    { key: 'roadmap', label: 'Lộ trình', href: '#/roadmap', routes: ['roadmap', 'onboarding'], icon: ICONS.roadmap },
    { key: 'grammar', label: 'Ngữ pháp', href: '#/grammar', routes: ['grammar', 'grammar-item'] },
    { key: 'progress', label: 'Tiến bộ', href: '#/progress', routes: ['progress'] },
    { key: 'documents', label: 'Tài liệu', href: '#/documents', routes: ['documents', 'document'] },
    { key: 'reading', label: 'Đọc hiểu', href: '#/reading', routes: ['reading'] },
    { key: 'profile', label: 'Hồ sơ', href: '#/profile', routes: ['profile'] },
    { key: 'coach', label: brand?.features?.coach ?? 'Coach', href: '#/ai', routes: ['ai', 'ai-admin'] },
    { key: 'science', label: 'Phương pháp học', href: '#/science', routes: ['science'] },
    { key: 'sources', label: 'Nguồn', href: '#/sources', routes: ['sources'] },
  ];
}

// Thanh trên đầu (laptop): việc hằng ngày trước (Hôm nay, Ôn tập), rồi tới nội dung và theo dõi.
export const TOP_KEYS = ['home', 'review', 'lessons', 'grammar', 'roadmap', 'progress'];

// Thanh tab ở đáy (điện thoại): 4 mục chính, sau đó là nút «Thêm».
export const TAB_KEYS = ['home', 'review', 'lessons', 'roadmap'];

export const MORE_ICON = ICONS.more;

/** Các mục lấy theo danh sách khoá, giữ thứ tự của danh sách khoá. */
export function pick(items, keys) {
  return keys.map((k) => items.find((i) => i.key === k)).filter(Boolean);
}

/** Các mục nằm trong «Thêm» của một thanh (mặc định thanh tab), giữ thứ tự của navItems. */
export function moreItems(items, shown = TAB_KEYS) {
  return items.filter((i) => !shown.includes(i.key));
}

/** Khoá của mục đang sáng cho tên màn hiện tại; không mục nào thì null (ví dụ màn kanji). */
export function activeKey(items, routeName) {
  return items.find((i) => i.routes.includes(routeName))?.key ?? null;
}

/** Nút «Thêm» sáng khi màn hiện tại thuộc một mục trong «Thêm» của thanh đó (mặc định thanh tab). */
export function moreActive(items, routeName, shown = TAB_KEYS) {
  const key = activeKey(items, routeName);
  return key !== null && !shown.includes(key);
}

// Màn tổng quan và danh sách: trên laptop nới bề ngang, chia 2 cột. Các màn khác (đang học,
// chi tiết một mục, biểu mẫu) giữ một cột hẹp cho dễ tập trung.
// Ba nhóm bố cục: Dashboard (home, progress, roadmap), Library (lessons, grammar, kanji…) dùng bề ngang rộng;
// Focus (review, quick, reading) giữ một cột hẹp. Màn biểu mẫu và chi tiết một bài giữ cột hẹp.
const WIDE_ROUTES = [
  'home',
  'progress',
  'roadmap',
  'lessons',
  'grammar',
  'grammar-item',
  'kanji',
  'component',
  'sources',
  'ai',
  'ai-admin',
  'science',
];

/** Màn này có dùng bố cục rộng trên laptop không. */
export function isWide(routeName) {
  return WIDE_ROUTES.includes(routeName);
}

// Màn đang học (Focus): trên điện thoại ẩn thanh tab ở đáy để tập trung; màn tự có nút thoát.
const FOCUS_ROUTES = ['review', 'quick'];

/** Màn này có bật chế độ tập trung (ẩn thanh tab trên điện thoại) không. */
export function isFocus(routeName) {
  return FOCUS_ROUTES.includes(routeName);
}
