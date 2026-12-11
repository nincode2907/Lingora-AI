/**
 * Knowledge Radar ở giao diện: hàm thuần cho thẻ thông báo của Coach (Hôm nay) và bảng Radar (Lộ
 * trình). Số liệu và lời đều do máy chủ tính; ở đây chỉ chọn cái gì hiện.
 */

/** Ngày `YYYY-MM-DD` → `dd/mm/yyyy`. */
export function vnDate(iso) {
  if (!iso || !/^\d{4}-\d{2}-\d{2}/.test(iso)) return '';
  const [y, m, d] = iso.slice(0, 10).split('-');
  return `${d}/${m}/${y}`;
}

/** Dòng ngày dự kiến của thông báo: chỉ hiện khi simulator của máy chủ tính ra sớm hơn thật (`days_saved`). */
export function etaChange(notice) {
  if (!notice?.eta_before || !notice?.eta_after || !(notice.days_saved > 0)) return null;
  return { before: vnDate(notice.eta_before), after: vnDate(notice.eta_after), days: notice.days_saved };
}

/** Các nhóm của bảng Radar, theo thứ tự hiện; nhóm rỗng bỏ. */
export function radarSections(summary) {
  if (!summary) return [];
  const out = [
    { key: 'confirmed', title: 'Đã xác nhận biết từ trước', items: summary.confirmed ?? [] },
    { key: 'pending', title: 'Đã đúng, chờ thêm bằng chứng', items: summary.pending ?? [] },
    { key: 'claims', title: 'Sếp kể đã học, chưa kiểm chứng', items: summary.claims ?? [] },
    { key: 'reopened', title: 'Sai lại sau khi xác nhận, đã về lịch học', items: summary.reopened ?? [] },
  ];
  return out.filter((s) => s.items.length > 0);
}

/** Dòng tóm tắt câu thăm dò; chưa có câu nào thì nói rõ. */
export function exploreLine(stats) {
  if (!stats || !stats.answered) return 'Chưa có câu thăm dò nào. Mỗi buổi ôn em xen một, hai câu về phần mình chưa học cùng nhau.';
  return `${stats.window_days} ngày qua: ${stats.correct}/${stats.answered} câu thăm dò đúng.`;
}

/** Đường dẫn tới trang của một mục. */
export function itemHref(it) {
  if (it.kind === 'grammar') return `#/grammar/${it.item_id}`;
  if (it.kind === 'kanji') return `#/kanji/${encodeURIComponent(it.text)}`;
  return null;
}
