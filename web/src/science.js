// Dữ liệu màn «Khoa học đằng sau Lingora» (#/science). Dữ liệu tĩnh do hệ thống quản lý, KHÔNG do AI viết.
//
// Luật trung thực (sếp đã duyệt kế hoạch):
//   - Chỉ liệt kê phương pháp app đang thực sự làm (mỗi mục có `where`: nơi trong mã để kiểm lại).
//   - Trích dẫn chỉ vào đây sau khi đã tra thật (Crossref API + doi.org) và ghi `verified: true`
//     cùng ngày tra. Không tra được thì bỏ trích dẫn, giữ phương pháp không có DOI.
//   - Mỗi phương pháp mang đúng một mức bằng chứng trong EVIDENCE (bộ nhãn cố định).
//   - Không nói Lingora đã được chứng minh khoa học (HONESTY_NOTE).
//   - Nhóm «đang chuẩn bị» (PLANNED) chưa có trong app: không nhãn bằng chứng, không nguồn.
//
// Tên thương hiệu trong chữ (`how`) viết bằng {quick}, {growth}, {path}; `fill` thay bằng tên trong
// assets/brand/brand.json để không gõ lại tên ở nhiều nơi.

import registry from '../../server/science/methods.json' with { type: 'json' };

// Learning Method Registry: nguồn duy nhất là server/science/methods.json (máy chủ Rust nạp cùng tệp
// này bằng include_str!). Mỗi phương pháp có thêm:
//   applicable_to: các tình huống (SITUATIONS) app dùng phương pháp này.
//   decided_by: "code" (app tự biết đang dùng) hoặc "ai" (Coach chọn).
//   rules: app áp dụng thế nào, viết ngắn.
//   why_here: mỗi tình huống một câu lý do, gọi người học là "sếp".
// Không thêm phương pháp, nguồn, DOI hay mức bằng chứng ở đây: chỉ thêm vào JSON sau khi đã tra thật.

export const VERIFIED_ON = registry.verified_on;
export const VERIFIED_VIA = registry.verified_via;

/** Bộ nhãn mức bằng chứng cố định. `hint`: một câu giải nghĩa nhãn. */
export const EVIDENCE = registry.evidence;

/** Nhóm lọc (khớp thứ tự ở bộ chọn). */
export const CATEGORIES = registry.categories;

export const HONESTY_NOTE = registry.honesty_note;

/** Trích dẫn đã tra. Mỗi mục: tác giả, năm, tên bài, tạp chí, DOI; `verified` bắt buộc đi kèm ngày tra. */
export const SOURCES = registry.sources;

/**
 * Các phương pháp app đang làm thật.
 *   where: chỗ trong mã đã kiểm (không hiện ra giao diện).
 *   caveat: giới hạn trung thực của lời nói về nghiên cứu (hiện ra).
 *   sources: khoá trong SOURCES; để trống nếu không có nghiên cứu nào được tra.
 */
export const METHODS = registry.methods;

/** Bộ tình huống cố định: nơi trong app có thể cần nói “đang dùng phương pháp nào”. */
export const SITUATIONS = {
  today_plan: 'Kế hoạch hôm nay',
  review: 'Lượt ôn tập',
  quick: 'Buổi 5 phút',
  new_item: 'Học mục mới',
  wrong_answer: 'Sau câu trả lời sai',
  hint: 'Khi xin gợi ý',
  confusable_pair: 'Cặp dễ nhầm',
  roadmap_unit: 'Lộ trình và Unit',
  progress: 'Xem tiến bộ',
  coach_advice: 'Lời khuyên của Coach',
  grammar_lesson: 'Bài giảng ngữ pháp',
};

/** Phương pháp đang chuẩn bị: chưa có trong app, nên không nhãn bằng chứng, không nguồn. Hiện không còn mục nào. */
export const PLANNED = [];

/** Thay {quick}, {growth}, {path} bằng tên thương hiệu trong brand.json. */
export function fill(text, brand) {
  const f = brand?.features ?? {};
  return String(text ?? '').replace(/\{(quick|growth|path|coach)\}/g, (m, k) => f[k] ?? m);
}

export function methodById(id) {
  return METHODS.find((m) => m.id === id) ?? null;
}

/** Danh sách theo nhóm lọc; `all` hoặc nhóm lạ thì giữ đủ. */
export function byCategory(category) {
  return category && category !== 'all' ? METHODS.filter((m) => m.category === category) : METHODS;
}

/** Nguồn của một phương pháp, theo thứ tự năm mới trước. */
export function sourcesOf(method) {
  return (method.sources ?? [])
    .map((k) => SOURCES[k])
    .filter(Boolean)
    .sort((a, b) => b.year - a.year);
}

export function doiUrl(doi) {
  return `https://doi.org/${doi}`;
}

/** Nhãn mức bằng chứng của một phương pháp. */
export function evidenceLabel(method) {
  return EVIDENCE[method.evidence]?.label ?? '';
}

/** Các phương pháp dùng được trong một tình huống, theo thứ tự trong registry. */
export function methodsFor(situation) {
  return METHODS.filter((m) => m.applicable_to?.includes(situation));
}

/** Câu “vì sao áp dụng ở đây” của một phương pháp (nhận object hoặc id) trong một tình huống; không có thì rỗng. */
export function whyHere(method, situation) {
  const m = typeof method === 'string' ? methodById(method) : method;
  return m?.why_here?.[situation] ?? '';
}

// Tuỳ chọn hiển thị lớp khoa học trong bài học. Mặc định “tối giản”.
export const DISPLAY_KEY = 'lingora.science.display';
export const DISPLAY_MODES = [
  { value: 'hide', label: 'Ẩn trong bài học' },
  { value: 'minimal', label: 'Tối giản — chỉ hiện khi phù hợp' },
  { value: 'detail', label: 'Chi tiết — hiện tên và lý do áp dụng' },
];
export const DEFAULT_DISPLAY = 'minimal';

/** Đọc tuỳ chọn từ storage (kiểu localStorage); giá trị lạ, thiếu hoặc storage lỗi thì về “tối giản”. */
export function readDisplay(storage) {
  try {
    const v = storage?.getItem(DISPLAY_KEY);
    return DISPLAY_MODES.some((m) => m.value === v) ? v : DEFAULT_DISPLAY;
  } catch {
    return DEFAULT_DISPLAY;
  }
}

/** Ghi tuỳ chọn; trả về giá trị đã chuẩn hoá (giá trị lạ thành “tối giản”). Storage lỗi thì bỏ qua. */
export function writeDisplay(storage, mode) {
  const v = DISPLAY_MODES.some((m) => m.value === mode) ? mode : DEFAULT_DISPLAY;
  try {
    storage?.setItem(DISPLAY_KEY, v);
  } catch {
    /* ghi không được thì thôi, vẫn dùng giá trị trong bộ nhớ */
  }
  return v;
}
