// Dấu «do Lingora Coach soạn» trên thẻ: một dòng nhỏ cho cả thẻ, liệt kê đúng các phần AI soạn đang
// hiện trên thẻ này. Phần lấy từ dữ liệu gốc hoặc do sếp sửa tay thì không nằm trong danh sách.

/** Ghép nhãn thành «Nghĩa, câu ví dụ và âm Hán Việt» (chữ đầu viết hoa). */
export function joinLabels(labels) {
  const l = labels.filter(Boolean);
  if (l.length === 0) return '';
  const text = l.length === 1 ? l[0] : `${l.slice(0, -1).join(', ')} và ${l[l.length - 1]}`;
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const isAi = (sourced) => sourced?.origin === 'ai';

/** Mặt sau thẻ từ: nghĩa, câu ví dụ (cả câu hay bản dịch), âm Hán Việt, cảnh báo Hán Việt. */
export function aiFieldsOfWord(word) {
  if (!word) return [];
  const out = [];
  if (word.meanings_vi?.value?.length && isAi(word.meanings_vi)) out.push('nghĩa');
  const ex = word.examples?.[0];
  if (ex && (ex.origin === 'ai' || (ex.translation_vi?.value && isAi(ex.translation_vi)))) out.push('câu ví dụ');
  if (word.han_viet?.value && isAi(word.han_viet)) out.push('âm Hán Việt');
  if (word.han_viet_warning?.value && isAi(word.han_viet_warning)) out.push('cảnh báo Hán Việt');
  return out;
}

/** Mặt sau thẻ kanji: âm Hán Việt, nghĩa, mẹo nhớ. */
export function aiFieldsOfKanji(kanji) {
  if (!kanji) return [];
  const out = [];
  if (kanji.han_viet?.length && kanji.han_viet_origin === 'ai') out.push('âm Hán Việt');
  if (kanji.meanings_vi?.value?.length && isAi(kanji.meanings_vi)) out.push('nghĩa');
  if (kanji.mnemonic?.value && isAi(kanji.mnemonic)) out.push('mẹo nhớ');
  return out;
}

/**
 * Thẻ ngữ pháp: nghĩa, giải thích, cách giảng khác. `edited` là các trường sếp vừa sửa ngay trên
 * thẻ (máy chủ chưa gửi lại bản mới), ví dụ `{ explanation_vi: true }`.
 */
export function aiFieldsOfGrammar(grammar, edited = {}) {
  if (!grammar) return [];
  const out = [];
  if (grammar.meanings_vi?.value?.length && isAi(grammar.meanings_vi) && !edited.meanings_vi) out.push('nghĩa');
  if (grammar.explanation_vi?.value && isAi(grammar.explanation_vi) && !edited.explanation_vi) out.push('giải thích');
  if (grammar.explanation_alt?.value && isAi(grammar.explanation_alt)) out.push('cách giảng khác');
  return out;
}
