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

export const VERIFIED_ON = '2026-12-10';
export const VERIFIED_VIA = 'Crossref API và doi.org';

/** Bộ nhãn mức bằng chứng cố định. `hint`: một câu giải nghĩa nhãn. */
export const EVIDENCE = {
  strong: {
    label: 'Bằng chứng nghiên cứu mạnh',
    hint: 'Nhiều nghiên cứu thực nghiệm và bài tổng hợp cho cùng một kết luận.',
  },
  contextual: {
    label: 'Phụ thuộc bối cảnh',
    hint: 'Có nghiên cứu ủng hộ, nhưng hiệu quả đổi theo cách làm và hoàn cảnh.',
  },
  framework: {
    label: 'Khung lý thuyết',
    hint: 'Một lý thuyết được dùng để thiết kế; chưa phải bằng chứng trực tiếp cho cách làm trong app.',
  },
  tip: {
    label: 'Mẹo thực hành',
    hint: 'Kinh nghiệm làm việc; chưa có nghiên cứu nào khẳng định đây là mức tối ưu.',
  },
};

/** Nhóm lọc (khớp thứ tự ở bộ chọn). */
export const CATEGORIES = [
  { value: 'all', label: 'Tất cả' },
  { value: 'memory', label: 'Trí nhớ' },
  { value: 'learning', label: 'Học tập' },
  { value: 'habit', label: 'Thói quen' },
];

export const HONESTY_NOTE =
  'Lingora không phải là phương pháp đã được chứng minh khoa học. Các nghiên cứu dưới đây nói về nguyên tắc học nói chung; Lingora vận dụng chúng theo cách ghi ở từng thẻ và chưa có nghiên cứu nào kiểm chứng riêng ứng dụng này.';

/** Trích dẫn đã tra. Mỗi mục: tác giả, năm, tên bài, tạp chí, DOI; `verified` bắt buộc đi kèm ngày tra. */
export const SOURCES = {
  'cepeda-2006': {
    authors: 'Cepeda, N. J., Pashler, H., Vul, E., Wixted, J. T., & Rohrer, D.',
    year: 2006,
    title: 'Distributed practice in verbal recall tasks: A review and quantitative synthesis',
    journal: 'Psychological Bulletin',
    volume: '132',
    issue: '3',
    pages: '354–380',
    doi: '10.1037/0033-2909.132.3.354',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'kim-webb-2022': {
    authors: 'Kim, S. K., & Webb, S.',
    year: 2022,
    title: 'The effects of spaced practice on second language learning: A meta-analysis',
    journal: 'Language Learning',
    volume: '72',
    issue: '1',
    pages: '269–319',
    doi: '10.1111/lang.12479',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'dunlosky-2013': {
    authors: 'Dunlosky, J., Rawson, K. A., Marsh, E. J., Nathan, M. J., & Willingham, D. T.',
    year: 2013,
    title: 'Improving students’ learning with effective learning techniques: Promising directions from cognitive and educational psychology',
    journal: 'Psychological Science in the Public Interest',
    volume: '14',
    issue: '1',
    pages: '4–58',
    doi: '10.1177/1529100612453266',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'roediger-karpicke-2006': {
    authors: 'Roediger, H. L., & Karpicke, J. D.',
    year: 2006,
    title: 'Test-enhanced learning: Taking memory tests improves long-term retention',
    journal: 'Psychological Science',
    volume: '17',
    issue: '3',
    pages: '249–255',
    doi: '10.1111/j.1467-9280.2006.01693.x',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'harkin-2016': {
    authors: 'Harkin, B., Webb, T. L., Chang, B. P. I., Prestwich, A., Conner, M., Kellar, I., Benn, Y., & Sheeran, P.',
    year: 2016,
    title: 'Does monitoring goal progress promote goal attainment? A meta-analysis of the experimental evidence',
    journal: 'Psychological Bulletin',
    volume: '142',
    issue: '2',
    pages: '198–229',
    doi: '10.1037/bul0000025',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'locke-latham-2002': {
    authors: 'Locke, E. A., & Latham, G. P.',
    year: 2002,
    title: 'Building a practically useful theory of goal setting and task motivation: A 35-year odyssey',
    journal: 'American Psychologist',
    volume: '57',
    issue: '9',
    pages: '705–717',
    doi: '10.1037/0003-066X.57.9.705',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
  'hattie-timperley-2007': {
    authors: 'Hattie, J., & Timperley, H.',
    year: 2007,
    title: 'The power of feedback',
    journal: 'Review of Educational Research',
    volume: '77',
    issue: '1',
    pages: '81–112',
    doi: '10.3102/003465430298487',
    verified: true,
    verified_on: VERIFIED_ON,
    verified_via: VERIFIED_VIA,
  },
};

/**
 * Các phương pháp app đang làm thật.
 *   where: chỗ trong mã đã kiểm (không hiện ra giao diện).
 *   caveat: giới hạn trung thực của lời nói về nghiên cứu (hiện ra).
 *   sources: khoá trong SOURCES; để trống nếu không có nghiên cứu nào được tra.
 */
export const METHODS = [
  {
    id: 'spaced-repetition',
    category: 'memory',
    name: 'Lặp lại ngắt quãng',
    term: 'Spaced repetition',
    principle: 'Ôn lại một điều theo các khoảng cách ngày càng giãn ra thì nhớ lâu hơn là ôn dồn một lúc.',
    how: 'Mỗi thẻ có lịch ôn riêng do thuật toán FSRS tính từ các lần sếp trả lời; thẻ nào đến hạn mới hiện ở màn Ôn tập.',
    link: { href: '#/review', label: 'Mở Ôn tập' },
    caveat: 'Các nghiên cứu nói về việc giãn cách ôn tập nói chung, không phải riêng thuật toán FSRS.',
    evidence: 'strong',
    sources: ['cepeda-2006', 'kim-webb-2022', 'dunlosky-2013'],
    where: 'server/src/memory (FSRS, lịch từng thẻ), màn Ôn tập',
  },
  {
    id: 'active-recall',
    category: 'memory',
    name: 'Chủ động nhớ lại',
    term: 'Active recall (test-enhanced learning)',
    principle: 'Tự nhớ lại đáp án trước khi xem thì nhớ lâu hơn là đọc đi đọc lại.',
    how: 'Thẻ lật bắt sếp nghĩ trước rồi mới lật. Các bài gõ kana, điền chỗ trống, chọn đáp án cũng hỏi trước, đáp án chỉ hiện sau khi sếp trả lời.',
    link: { href: '#/review', label: 'Mở Ôn tập' },
    caveat: 'Thẻ lật do sếp tự chấm nên độ chính xác phụ thuộc vào sếp. Điểm năng lực chỉ tính câu có chấm đúng sai.',
    evidence: 'strong',
    sources: ['roediger-karpicke-2006', 'dunlosky-2013'],
    where: 'web/src/components/FlipCard.svelte, KanaInput.svelte, ExerciseCard.svelte; server/src/assessment',
  },
  {
    id: 'five-minute-rule',
    category: 'habit',
    name: 'Quy tắc 5 phút',
    term: 'Five-minute rule',
    principle: 'Đặt mức bắt đầu thật nhỏ để bớt ngại; làm xong 5 phút đã tính là một buổi học.',
    how: '{quick} dựng sẵn một gói câu, một chạm là học, không có đồng hồ đếm ngược. Hết gói, sếp học thêm hoặc dừng; cả hai đều tính là xong.',
    link: { href: '#/quick', label: 'Bắt đầu 5 phút' },
    caveat: 'Đây là mẹo thực hành. Không có nghiên cứu nào nói 5 phút là mức tối ưu.',
    evidence: 'tip',
    sources: [],
    where: 'web/src/screens/Quick.svelte, server/src/planner/quick.rs',
  },
  {
    id: 'progress-tracking',
    category: 'habit',
    name: 'Theo dõi tiến độ',
    term: 'Progress monitoring',
    principle: 'Nhìn thấy mình đã tiến được bao xa giúp giữ mục tiêu; theo dõi đều đặn thường giúp đạt mục tiêu hơn là không theo dõi.',
    how: '{growth} cho sếp xem số kiến thức đã nhớ chắc, các ngày đã học, bản đồ năng lực 30 ngày và những câu từng sai nay đã đúng. Tất cả do app tính từ nhật ký trả lời.',
    link: { href: '#/progress', label: 'Mở Tiến bộ' },
    caveat: 'Hiệu quả thay đổi theo cách theo dõi; app chỉ hiện số liệu thật, không có phần thưởng hay bảng xếp hạng.',
    evidence: 'contextual',
    sources: ['harkin-2016'],
    where: 'server/src/motivation/growth.rs, web/src/screens/Progress.svelte, GrowthHero.svelte',
  },
  {
    id: 'goal-chunking',
    category: 'learning',
    name: 'Chia nhỏ mục tiêu',
    term: 'Proximal goals (milestones)',
    principle: 'Mục tiêu cụ thể, chia thành các mốc gần, giúp biết rõ việc cần làm tiếp theo.',
    how: '{path} chia mục tiêu của sếp thành chặng và cột mốc, mỗi mốc có số ngày và hạn dự kiến.',
    link: { href: '#/roadmap', label: 'Mở Lộ trình' },
    caveat: 'Đây là khung lý thuyết về đặt mục tiêu; chưa có nghiên cứu nào kiểm chứng riêng cách chia mốc của app.',
    evidence: 'framework',
    sources: ['locke-latham-2002'],
    where: 'server/src/planner/roadmap.rs (chặng, cột mốc), web/src/screens/Roadmap.svelte',
  },
  {
    id: 'immediate-feedback',
    category: 'learning',
    name: 'Phản hồi ngay sau mỗi câu',
    term: 'Formative feedback',
    principle: 'Biết ngay mình đúng hay sai, và vì sao, giúp sửa lỗi sớm hơn.',
    how: 'Máy chủ chấm xong là hiện đáp án đúng. Mẫu ngữ pháp hiện giải thích đã lưu sẵn. Câu sai được ghi lại để phân loại lỗi ở nền.',
    link: { href: '#/review', label: 'Mở Ôn tập' },
    caveat: 'Hiệu quả của phản hồi tuỳ loại phản hồi và hoàn cảnh.',
    evidence: 'contextual',
    sources: ['hattie-timperley-2007'],
    where: 'server/src/http/mod.rs (answer), assessment/mistake.rs, web/src/components/ResultBanner.svelte, GrammarCard.svelte',
  },
  {
    id: 'hint-ladder',
    category: 'learning',
    name: 'Thang gợi ý',
    term: 'Graduated hints',
    principle: 'Khi chưa nhớ ra, gợi ý từng nấc nhỏ để sếp vẫn tự nghĩ ra đáp án, thay vì xem đáp án ngay.',
    how: 'Ở câu chọn, gõ kana và bài ngữ pháp có liên kết «Cho sếp một gợi ý»: nấc 1 là gợi ý đã lưu sẵn, nấc 2 loại bớt một lựa chọn sai hoặc cho chữ đầu, nấc 3 là «Xem đáp án». Đúng sau gợi ý tính là «Khó» nên thẻ quay lại sớm hơn. Gợi ý do máy tính sẵn, không gọi AI.',
    link: { href: '#/review', label: 'Mở Ôn tập' },
    caveat: 'Đây là cách làm của Lingora. Có nghiên cứu về gợi ý khi luyện nhớ, nhưng Lingora chưa kiểm nguồn nên chưa ghi ở đây.',
    evidence: 'tip',
    sources: [],
    where: 'server/src/planner/hint.rs, assessment/mod.rs (grade_with_hints), web/src/components/HintLadder.svelte',
  },
  {
    id: 'interleaving-confusables',
    category: 'learning',
    name: 'Luyện cặp dễ nhầm',
    term: 'Contrast practice',
    principle: 'Đặt hai mẫu dễ nhầm cạnh nhau để tập phân biệt chúng, thay vì ôn riêng từng mẫu.',
    how: 'Khi sếp trả lời sai một mẫu ngữ pháp có mẫu dễ nhầm đã học, lượt ôn kế tiếp đặt hai mẫu liền nhau với câu hỏi «Mẫu nào có nghĩa…?», tối đa hai cặp mỗi lượt. Câu hỏi do máy dựng từ nghĩa đã lưu.',
    link: { href: '#/review', label: 'Mở Ôn tập' },
    caveat: 'Đây là cách làm của Lingora. Có nghiên cứu về luyện đan xen, nhưng Lingora chưa kiểm nguồn nên chưa ghi ở đây.',
    evidence: 'tip',
    sources: [],
    where: 'server/src/planner/contrast.rs, web/src/components/ExerciseCard.svelte',
  },
];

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
