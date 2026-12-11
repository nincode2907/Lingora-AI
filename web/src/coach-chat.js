// Phần tính toán thuần của tấm Chat với Coach (components/CoachChat.svelte): ngữ cảnh màn gửi kèm câu
// hỏi, nhịp hỏi lại lời đáp, chữ hiển thị. Không gọi mạng, không đụng DOM.

/** Màn (tên route của router.js) → mã màn máy chủ nhận (coach::chat::SCREENS). */
const SCREEN_OF = {
  home: 'home',
  review: 'review',
  quick: 'quick',
  roadmap: 'roadmap',
  progress: 'progress',
  grammar: 'grammar',
  'grammar-item': 'grammar',
  kanji: 'kanji',
  component: 'kanji',
  lessons: 'lesson',
  lesson: 'lesson',
  documents: 'documents',
  document: 'documents',
  reading: 'documents',
};

/** Màn không hiện nút Coach: khảo sát đầu vào (chưa có gì để hỏi) và chính màn quản trị Coach. */
const HIDDEN_ON = ['onboarding'];

export function chatAvailable(routeName) {
  return !HIDDEN_ON.includes(routeName);
}

/**
 * Ngữ cảnh gửi kèm mỗi câu hỏi: màn đang mở và mục đang xem (mẫu ngữ pháp theo mã, chữ Hán theo chữ).
 * Sếp không phải kể lại mình đang xem gì.
 */
export function chatContext(route) {
  const ctx = { screen: SCREEN_OF[route?.name] ?? 'other' };
  if (route?.name === 'grammar-item' && Number.isInteger(route.id)) ctx.item_id = route.id;
  if (route?.name === 'kanji' && route.ch) ctx.kanji = route.ch;
  return ctx;
}

/** Hai ngữ cảnh có cùng màn và cùng mục không (đổi thì tải lại câu gợi ý). */
export function sameContext(a, b) {
  return a?.screen === b?.screen && (a?.item_id ?? null) === (b?.item_id ?? null) && (a?.kanji ?? '') === (b?.kanji ?? '');
}

/** Số lần hỏi lại tối đa cho một câu (khoảng 8 phút; quá thì máy chủ tự để app trả lời thay). */
export const POLL_LIMIT = 200;

/** Chờ bao lâu (ms) trước lần hỏi lại thứ `attempt` (từ 0): nhanh lúc đầu, thưa dần. */
export function pollDelay(attempt) {
  if (attempt < 5) return 1200;
  if (attempt < 20) return 2500;
  return 4000;
}

export function isPending(turn) {
  return turn?.status === 'pending';
}

/** Lời đáp tách đoạn theo dòng trống hoặc xuống dòng; bỏ đoạn rỗng. */
export function paragraphs(text) {
  return String(text ?? '')
    .split(/\n+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

/** Dòng ghi nguồn của một lời đáp: lời do app soạn phải ghi rõ, lời AI thì không cần chữ thêm. */
export function sourceNote(turn) {
  if (turn?.status !== 'done') return '';
  return turn.source === 'code' ? 'Lời do app soạn từ số liệu, không qua AI.' : '';
}

const KIND_LABELS = {
  quick: 'Trả lời nhanh',
  advice: 'Tư vấn cho hôm nay',
  strategy: 'Phân tích chiến lược',
  teach: 'Giảng kiến thức',
  compare: 'So sánh phương án',
};

export function answerKindLabel(kind) {
  return KIND_LABELS[kind] ?? '';
}

/** Chữ của thẻ đề xuất đổi nhịp học. */
export function paceProposalText(p) {
  if (!p || p.type !== 'pace') return '';
  if (p.current_minutes == null) return `Đổi nhịp học thành ${p.minutes} phút mỗi ngày`;
  const dir = p.minutes < p.current_minutes ? 'xuống' : 'lên';
  return `Đổi nhịp học từ ${p.current_minutes} ${dir} ${p.minutes} phút mỗi ngày`;
}

/**
 * Trạng thái thẻ đề xuất do máy chủ đọc lại mỗi lần tải (`proposal.status`), đổi sang khoá hiển thị
 * của thẻ. Rỗng: còn chờ sếp quyết.
 */
export function proposalState(p) {
  if (!p) return '';
  if (p.type === 'pace') return p.status === 'applied' ? 'applied' : '';
  switch (p.status) {
    case 'accepted':
      return 'accepted';
    case 'rejected':
      return 'rejected';
    case 'expired':
    case 'evaluated':
      return 'closed';
    default:
      return '';
  }
}

const ITEM_KIND = { word: 'Từ', kanji: 'Chữ Hán', grammar: 'Ngữ pháp' };

/** Nhãn nhỏ của một thẻ kiến thức: loại và cấp JLPT. */
export function itemBadge(item) {
  const kind = ITEM_KIND[item?.kind] ?? '';
  return item?.level ? `${kind} · N${item.level}` : kind;
}

/** Câu hỏi hợp lệ để gửi: có chữ, không quá giới hạn, không có câu nào đang chờ. */
export function canSend(text, { busy = false, max = 400 } = {}) {
  const t = String(text ?? '').trim();
  return !busy && t.length >= 2 && t.length <= max;
}
