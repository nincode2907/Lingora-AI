// Trạng thái bài «Sắp xếp câu», tách khỏi giao diện để kiểm bằng `node --test`.
//
// Máy chủ gửi các mảnh đã xáo: `[{ index, text }]`, `index` là vị trí đúng theo mẫu. Sếp chạm mảnh ở
// «kho» để đưa xuống «câu đang ghép»; chạm mảnh trong câu để trả về kho. Gửi lên máy chủ là dãy
// `index` theo thứ tự đã ghép (máy chủ chấm, chấp nhận cả các thứ tự đúng khác).
// Các hàm không sửa trạng thái cũ, trả trạng thái mới.

/** Trạng thái đầu: mọi mảnh ở kho theo thứ tự máy chủ gửi, câu còn trống. */
export function startOrdering(pieces) {
  return { pieces: pieces.map((p) => ({ index: p.index, text: p.text })), chosen: [] };
}

/** Các mảnh còn ở kho, giữ thứ tự gửi. */
export function bankOf(state) {
  const used = new Set(state.chosen);
  return state.pieces.filter((p) => !used.has(p.index));
}

/** Các mảnh đã ghép, theo thứ tự sếp chọn. */
export function sentenceOf(state) {
  const byIndex = new Map(state.pieces.map((p) => [p.index, p]));
  return state.chosen.map((i) => byIndex.get(i)).filter(Boolean);
}

/** Đưa mảnh `index` từ kho xuống cuối câu. Mảnh không có trong kho thì giữ nguyên trạng thái. */
export function pick(state, index) {
  if (state.chosen.includes(index) || !state.pieces.some((p) => p.index === index)) return state;
  return { ...state, chosen: [...state.chosen, index] };
}

/** Trả mảnh `index` từ câu về kho. */
export function unpick(state, index) {
  if (!state.chosen.includes(index)) return state;
  return { ...state, chosen: state.chosen.filter((i) => i !== index) };
}

/** Xếp lại từ đầu. */
export function reset(state) {
  return { ...state, chosen: [] };
}

/** Đủ mọi mảnh thì mới gửi được. */
export function isComplete(state) {
  return state.chosen.length === state.pieces.length && state.pieces.length > 0;
}

/** Dãy `index` gửi lên máy chủ (rỗng khi chưa đủ mảnh). */
export function answerOrder(state) {
  return isComplete(state) ? [...state.chosen] : [];
}

/** Câu đang ghép dưới dạng chữ (không dấu cách: tiếng Nhật không ngăn từ). */
export function sentenceText(state) {
  return sentenceOf(state)
    .map((p) => p.text)
    .join('');
}
