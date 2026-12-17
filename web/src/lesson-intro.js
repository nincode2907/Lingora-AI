// Daily Classroom: giới thiệu kiến thức mới trước khi hỏi, và bản tổng kết kiến thức cuối buổi.
// Hàm thuần, không gọi AI: mọi nội dung lấy từ dữ liệu máy chủ đã gửi kèm thẻ (nghĩa, cách đọc, câu ví
// dụ, từ chứa chữ, bài giảng đã lưu). Kiểm bằng `node --test`.

import { exampleOf, studyHanViet } from './study-extras.js';
import { patternName, patternParts } from './grammar-view.js';
import { vietSlots } from './lesson-view.js';

/** Số mục giới thiệu liền một lượt trước khi luyện (chia nhỏ để không quá tải). */
export const INTRO_BATCH = 4;

export const KIND_LABELS = { word: 'Từ vựng', kanji: 'Chữ Hán', grammar: 'Ngữ pháp' };

// Đầu nhóm của thẻ «Giáo trình hôm nay»: «Ngữ pháp · 1 mẫu», «Kanji · 3 chữ», «Từ vựng · 6 từ».
const CURRICULUM_HEADS = { grammar: 'Ngữ pháp', kanji: 'Kanji', word: 'Từ vựng' };
const CURRICULUM_UNITS = { grammar: 'mẫu', kanji: 'chữ', word: 'từ' };

/** Nghĩa gọn cho danh sách: tối đa hai nghĩa đầu, nối bằng dấu phẩy, viết hoa chữ đầu. */
export function shortMeaning(meaning, max = 2) {
  const parts = String(meaning ?? '')
    .split(/[;；]/)
    .map((x) => x.trim())
    .filter(Boolean)
    .slice(0, max);
  const t = parts.join(', ');
  return t ? t[0].toLocaleUpperCase('vi') + t.slice(1) : '';
}

/** Loại kiến thức của một thẻ. */
export function kindOf(card) {
  if (card?.grammar) return 'grammar';
  if (card?.kanji) return 'kanji';
  return card?.word ? 'word' : '';
}

/** Thẻ là kiến thức mới chưa từng trả lời (máy chủ gắn `mode = new`). */
export function isNewCard(card) {
  return card?.mode === 'new' && !!kindOf(card);
}

function meaningText(entry) {
  const vi = entry?.meanings_vi?.value;
  if (Array.isArray(vi) && vi.length) return { text: vi.slice(0, 3).join('; '), main: vi[0], more: vi.slice(1, 4), provisional: false };
  // Từ chưa soạn xong: nghĩa dịch nhanh tiếng Việt trước, tiếng Anh sau cùng.
  const gloss = entry?.written ? entry?.gloss_vi?.value?.trim() : '';
  if (gloss) return { text: gloss, main: gloss, more: [], provisional: false };
  const en = entry?.meanings ?? (entry?.meaning_en ? [entry.meaning_en] : []);
  return en.length ? { text: en.slice(0, 3).join('; '), main: en[0], more: en.slice(1, 4), provisional: true } : null;
}

/** Tên ngắn và nghĩa ngắn của mục trên thẻ (cho giáo trình và bản tổng kết). */
export function labelOf(card) {
  const kind = kindOf(card);
  if (kind === 'grammar') {
    const g = card.grammar;
    const m = meaningText(g) ?? (g.gloss_vi?.value ? { text: g.gloss_vi.value, provisional: false } : null);
    return { kind, item_id: card.item_id, text: patternName(g.pattern, g.label_vi), reading: '', meaning: m?.text ?? '' };
  }
  if (kind === 'kanji') {
    const k = card.kanji;
    return { kind, item_id: card.item_id, text: k.literal, reading: studyHanViet(k).text, meaning: meaningText(k)?.text ?? '' };
  }
  if (kind === 'word') {
    const w = card.word;
    return {
      kind,
      item_id: card.item_id,
      text: w.written,
      reading: w.reading && w.reading !== w.written ? w.reading : '',
      meaning: meaningText(w)?.text ?? '',
    };
  }
  return null;
}

/**
 * Lô giới thiệu ở đầu hàng đợi: các thẻ mới liền nhau, cùng loại, mục chưa giới thiệu trong buổi (mỗi mục
 * một lần dù có nhiều thẻ kỹ năng), tối đa `INTRO_BATCH`. Rỗng khi thẻ đầu không phải kiến thức mới.
 */
export function introBatch(cards, seen, max = INTRO_BATCH) {
  const first = cards?.[0];
  if (!isNewCard(first) || seen.has(first.item_id)) return [];
  const kind = kindOf(first);
  const out = [];
  const ids = new Set();
  for (const c of cards) {
    if (!isNewCard(c) || kindOf(c) !== kind) break;
    if (seen.has(c.item_id) || ids.has(c.item_id)) continue;
    ids.add(c.item_id);
    out.push(c);
    if (out.length >= max) break;
  }
  return out;
}

/**
 * Nội dung một trang giới thiệu, theo loại:
 * - từ: chữ viết, cách đọc, nghĩa, câu ví dụ đã lưu;
 * - chữ Hán: âm Hán Việt (đã xác thực), nghĩa, âm On/Kun, các từ chứa chữ, mẹo nhớ, lưu ý nhiều cách đọc;
 * - ngữ pháp: nghĩa, bài giảng có cấu trúc đã lưu (`card.lesson`) hoặc giải thích đã lưu.
 */
export function introOf(card) {
  const kind = kindOf(card);
  if (kind === 'word') {
    const w = card.word;
    return {
      kind,
      head: w.written,
      reading: w.reading && w.reading !== w.written ? w.reading : '',
      alsoRead: (w.also_read ?? []).join('、'),
      hanViet: w.han_viet?.value ?? '',
      meaning: meaningText(w),
      example: exampleOf(card),
    };
  }
  if (kind === 'kanji') {
    const k = card.kanji;
    const words = (k.words ?? []).slice(0, 4);
    const readings = new Set(words.map((w) => w.kanji_reading).filter(Boolean));
    return {
      kind,
      head: k.literal,
      strokes: k.strokes ?? null,
      hanViet: studyHanViet(k).text,
      meaning: meaningText(k),
      on: (k.on ?? []).slice(0, 3),
      kun: (k.kun ?? []).slice(0, 3),
      words,
      mnemonic: k.mnemonic?.value ?? '',
      // Chữ có nhiều cách đọc: học cách đọc qua từng từ, không cố nhớ một âm duy nhất.
      manyReadings: readings.size > 1 || (k.on ?? []).length + (k.kun ?? []).length > 2,
    };
  }
  if (kind === 'grammar') {
    const g = card.grammar;
    const m = meaningText(g) ?? (g.gloss_vi?.value ? { text: g.gloss_vi.value, provisional: false } : null);
    return {
      kind,
      head: patternName(g.pattern, g.label_vi),
      meaning: m,
      lesson: card.lesson?.blocks?.length ? card.lesson : null,
      explanation: vietSlots(g.explanation_vi?.value ?? ''),
    };
  }
  return null;
}

/** Tên giai đoạn của buổi học theo thẻ đang hiện (đầu lượt): khởi động, củng cố, học mới theo loại. */
export function stageLabel(card, intro = false) {
  const kind = kindOf(card);
  if (intro) return `Kiến thức mới · ${KIND_LABELS[kind] ?? ''}`.replace(/ · $/, '');
  if (card?.mode === 'intervene') return 'Củng cố cùng Coach';
  if (card?.mode === 'new') return `Luyện kiến thức mới · ${KIND_LABELS[kind] ?? ''}`.replace(/ · $/, '');
  return 'Ôn lại';
}

/**
 * Bản tổng kết kiến thức của buổi từ sổ ghi của phiên: `learned` (mục mới đã luyện, gom theo loại) và
 * `fixed` (câu Coach can thiệp sếp tự làm đúng, không gợi ý: mới là nhớ lại trong buổi, còn chờ kiểm
 * chứng sau khoảng nghỉ). Không có gì thì cả hai rỗng: màn kết thúc không cố tạo lời khen.
 */
export function knowledgeSummary(log) {
  const groups = [];
  for (const kind of ['grammar', 'kanji', 'word']) {
    const items = (log?.learned ?? []).filter((x) => x.kind === kind);
    if (items.length) groups.push({ kind, label: KIND_LABELS[kind], items });
  }
  return { groups, fixed: log?.fixed ?? [], total: (log?.learned ?? []).length };
}

const SKILL_WORDS = { meaning: 'nghĩa', reading: 'cách đọc', recall: 'cách viết', kanji: 'chữ Hán', usage: 'cách dùng' };

/** «cách đọc», «nghĩa»… của một kỹ năng thẻ. */
export function skillWord(skill) {
  return SKILL_WORDS[skill] ?? '';
}

/**
 * Giáo trình hôm nay trên màn Hôm nay, từ `today.picks` (mục mới máy chủ đã chọn, kèm cách đọc và
 * nghĩa): gom theo loại, ngữ pháp trước. Trả { groups, total, title } hoặc null khi không có mục mới.
 */
export function curriculumOf(today) {
  const picks = today?.picks ?? [];
  if (!picks.length) return null;
  const groups = [];
  for (const kind of ['grammar', 'kanji', 'word']) {
    const items = picks
      .filter((p) => p.kind === kind)
      .map((p) => ({ ...p, main: kind === 'grammar' ? patternParts(p.text).main : p.text, short: shortMeaning(p.meaning) }));
    if (items.length) {
      groups.push({ kind, label: KIND_LABELS[kind], heading: `${CURRICULUM_HEADS[kind]} · ${items.length} ${CURRICULUM_UNITS[kind]}`, items });
    }
  }
  if (!groups.length) return null;
  const g = groups.find((x) => x.kind === 'grammar');
  const counts = groups
    .map((x) => `${x.items.length} ${x.kind === 'word' ? 'từ' : x.kind === 'kanji' ? 'chữ Hán' : 'mẫu ngữ pháp'}`)
    .join(', ');
  const title = g
    ? `Hôm nay mình học ${g.items.length === 1 ? `mẫu ${g.items[0].main}` : `${g.items.length} mẫu ngữ pháp`}`
    : `Hôm nay mình học ${counts}`;
  return { groups, total: picks.length, title, counts, focus: focusOf(today) };
}

/**
 * Mục tiêu hôm nay (C3): điểm giảng của kế hoạch dạy có các mục mới hôm nay, máy chủ đã chọn (tối đa
 * hai). Không phải mục tiêu của cả Unit. Trả { unit, lines: [{ title, text }] } hoặc null.
 */
export function focusOf(today) {
  const list = today?.focus ?? [];
  if (!list.length) return null;
  const units = [...new Set(list.map((f) => f.unit_title).filter(Boolean))];
  return {
    unit: units.length === 1 ? units[0] : '',
    lines: list.map((f) => ({ title: f.title ?? '', text: f.text })),
  };
}

/** Đầu đề chung khi bản kế hoạch cũ chưa có tên ngắn cho điểm giảng. */
export const BRIDGE_TITLE = 'Nối với điều sếp đã học';

/**
 * Thẻ kết nối của trang giới thiệu mục mới (C3): mục khác trước, mục đang học cuối, câu ví dụ và điểm
 * giảng. Lấy từ `card.bridge` (bản kế hoạch đã chốt của ngày, máy chủ dựng); không đủ hai mục thì null.
 */
/**
 * Cách hiển thị thẻ kết nối theo bản chất quan hệ (máy chủ chọn `layout`, nhanxet 14/12/2026 mục 4):
 * cùng chữ Hán, đối chiếu, kết hợp ngữ pháp, cùng ngữ cảnh. Không dùng mũi tên cho mọi loại, vì mũi tên
 * khiến các mục trông như sinh ra từ nhau.
 */
export const BRIDGE_LAYOUTS = {
  same_kanji: 'Cùng chữ Hán',
  contrast: 'Đối chiếu',
  grammar: 'Kết hợp ngữ pháp',
  context: 'Cùng ngữ cảnh',
};

export function bridgeOf(card) {
  const b = card?.bridge;
  if (!b || (b.items ?? []).length < 2) return null;
  const items = b.items.map((it) => ({
    id: it.id,
    text: it.kind === 'grammar' ? patternParts(it.text).main : it.text,
    reading: it.kind === 'word' && it.reading && it.reading !== it.text ? it.reading : '',
    meaning: shortMeaning(it.meaning),
    current: Boolean(it.current),
  }));
  const a = b.anchor;
  const hasKanji = (t) => /[\u4e00-\u9fff]/.test(t ?? '');
  const layout = BRIDGE_LAYOUTS[b.layout] ? b.layout : 'context';
  return {
    title: b.title || BRIDGE_TITLE,
    text: b.text,
    layout,
    layoutLabel: BRIDGE_LAYOUTS[layout],
    shared: layout === 'same_kanji' ? (b.shared ?? '') : '',
    items,
    anchor: a ? { ja: a.ja, kana: hasKanji(a.ja) ? a.kana : '', vi: a.vi, aiFilled: Boolean(a.ai_filled) } : null,
  };
}

/** Nhãn của bài luyện có hướng dẫn (C4): bài chữa một điểm yếu đã đo thì nói rõ. */
export function guidedLabel(ex) {
  return ex?.targets_weakness ? 'Luyện có hướng dẫn · chữa điểm yếu' : 'Luyện có hướng dẫn';
}
