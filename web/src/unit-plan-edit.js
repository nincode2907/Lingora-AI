// Sửa tay kế hoạch dạy của Unit (chế độ nâng cao): dựng thân lệnh PUT /units/{seq}/plan. Máy chủ kiểm
// bằng cùng luật với bản AI và ghi phiên bản mới `manual`; phần sửa tay được giữ khi AI soạn lại.

/** Đổi mục tiêu đầu ra. Rỗng thì không gửi. */
export function objectiveEdit(text) {
  const t = String(text ?? '').trim();
  return t ? { objective: t } : null;
}

/** Gỡ một câu ví dụ: gửi lại các câu còn lại (điểm giảng, bước luyện dựa trên câu đã gỡ bị bỏ theo). */
export function removeAnchorEdit(plan, key) {
  const anchors = (plan?.anchors ?? [])
    .filter((a) => a.key !== key)
    .map(({ key: k, ja, kana, vi, uses, focus }) => ({ key: k, ja, kana, vi, uses, focus: focus ?? [] }));
  return { anchors };
}

/** Gỡ một quan hệ phục vụ Unit. */
export function removeRelationEdit(rel) {
  return { remove_relations: [[rel.from, rel.to, rel.kind]] };
}

/** Nhãn một quan hệ để hiện: “見る ↔ 見せる”. */
export function relationLabel(rel, labels) {
  const name = (id) => labels?.[id] ?? `#${id}`;
  return `${name(rel.from)} ↔ ${name(rel.to)}`;
}
