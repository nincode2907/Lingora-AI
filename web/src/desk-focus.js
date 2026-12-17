// Đưa con trỏ vào ô gõ khi câu hiện ra, chỉ trên máy có chuột: điện thoại tự bật bàn phím che mất câu hỏi.
// Thuộc tính `autofocus` của trình duyệt chỉ chạy khi chưa có gì đang được chọn, nên sau khi bấm «Tiếp» thì
// ô gõ của câu kế không nhận con trỏ.

/** Có nên đưa con trỏ vào ô gõ không. `active` là phần tử đang giữ con trỏ. */
export function shouldFocus({ desktop, locked, active, node, dialogOpen }) {
  if (!desktop || locked || dialogOpen || active === node) return false;
  // Sếp đang gõ ở chỗ khác (ô chat Coach, ô sửa nghĩa): không giành con trỏ.
  const tag = active?.tagName ?? '';
  return !(tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || active?.isContentEditable);
}

/** Action Svelte: `use:deskFocus={locked}`; mở khoá lại (máy chủ nhắc gõ lại, lỗi mạng) thì nhận lại con trỏ. */
export function deskFocus(node, locked = false) {
  let alive = true;
  const run = (isLocked) =>
    requestAnimationFrame(() => {
      const desktop = matchMedia('(hover: hover) and (pointer: fine)').matches;
      const dialogOpen = !!document.querySelector('dialog[open], [role="dialog"]');
      if (alive && shouldFocus({ desktop, locked: isLocked, active: document.activeElement, node, dialogOpen })) {
        node.focus({ preventScroll: true });
      }
    });
  run(locked);
  return {
    update: run,
    destroy() {
      alive = false;
    },
  };
}
