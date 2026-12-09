// Trạng thái bài «Ghép cặp», tách khỏi giao diện để kiểm bằng `node --test`.
//
// Máy chủ gửi `lefts` (giữ thứ tự) và `rights` (đã xáo). Sếp chạm một vế trái rồi một vế phải để
// ghép; chạm lại vế đã ghép để gỡ. Gửi lên máy chủ là các cặp `[trái, phải]` theo thứ tự vế trái.
// Các hàm không sửa trạng thái cũ, trả trạng thái mới.

/** Trạng thái đầu: chưa chọn, chưa ghép. */
export function startMatching(lefts, rights) {
  return { lefts: [...lefts], rights: [...rights], selected: null, pairs: {} };
}

/** Vế phải đã được ghép với vế trái nào (hoặc `null`). */
export function leftOfRight(state, right) {
  const hit = Object.entries(state.pairs).find(([, r]) => r === right);
  return hit ? hit[0] : null;
}

/**
 * Chạm một vế trái: chưa ghép thì chọn nó (đổi lựa chọn nếu đang chọn vế khác); đã ghép thì gỡ cặp
 * đó và chọn lại nó.
 */
export function tapLeft(state, left) {
  if (!state.lefts.includes(left)) return state;
  if (state.selected === left) return { ...state, selected: null };
  const pairs = { ...state.pairs };
  delete pairs[left];
  return { ...state, pairs, selected: left };
}

/**
 * Chạm một vế phải: đang chọn một vế trái thì ghép (vế phải đã ghép với vế trái khác thì cặp cũ bị
 * gỡ); chưa chọn mà vế phải đã ghép thì gỡ cặp; còn lại không làm gì.
 */
export function tapRight(state, right) {
  if (!state.rights.includes(right)) return state;
  const owner = leftOfRight(state, right);
  if (state.selected === null) {
    if (owner === null) return state;
    const pairs = { ...state.pairs };
    delete pairs[owner];
    return { ...state, pairs };
  }
  const pairs = { ...state.pairs };
  if (owner !== null) delete pairs[owner];
  pairs[state.selected] = right;
  return { ...state, pairs, selected: null };
}

/** Đã ghép đủ mọi vế trái thì mới gửi được. */
export function isComplete(state) {
  return state.lefts.length > 0 && state.lefts.every((l) => l in state.pairs);
}

/** Các cặp `[trái, phải]` gửi lên máy chủ theo thứ tự vế trái (rỗng khi chưa đủ). */
export function answerPairs(state) {
  return isComplete(state) ? state.lefts.map((l) => [l, state.pairs[l]]) : [];
}
