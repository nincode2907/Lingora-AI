// Nhật ký vòng đời bài giảng ngữ pháp (nhanxet 12/12/2026): khi trang không tự hiện bài AI vừa soạn,
// nhật ký cho biết hỏng ở bước nào. Máy chủ ghi bước 1–2 vào log (`lesson_trace`); trang ghi bước 3–5
// ở đây:
//   event    — nhận tin “AI xong” (ai-watch) hoặc đến lượt hỏi định kỳ;
//   request  — gửi yêu cầu tải trang (mã yêu cầu tăng dần);
//   response — nhận trả lời: phiên bản bài, trạng thái việc; `stale` khi trả lời đến sau một yêu cầu mới
//              hơn và bị bỏ (không ghi đè dữ liệu mới);
//   render   — phiên bản bài thật sự có trên màn sau khi dựng.
// Lưu ở sessionStorage của tab (tối đa MAX dòng), xem ở màn Quản trị AI. Không gửi lên máy chủ.

const KEY = 'lingora:lesson-trace';
export const MAX = 80;

/** Thêm một dòng vào danh sách (thuần, để test): giữ MAX dòng mới nhất. */
export function appendEntry(list, entry) {
  const out = [...(Array.isArray(list) ? list : []), entry];
  return out.length > MAX ? out.slice(out.length - MAX) : out;
}

/**
 * Đọc nhật ký và tìm chỗ đứt: với mỗi mẫu, lần trả lời gần nhất có bài phiên bản R mà lần dựng sau đó
 * không hiện R. Trả danh sách `{ item, revision, at }`.
 */
export function findGaps(list) {
  const gaps = [];
  const last = new Map();
  for (const e of list ?? []) {
    if (e.step === 'response' && !e.stale && e.revision) last.set(e.item, e);
    if (e.step === 'render' && last.has(e.item)) {
      const r = last.get(e.item);
      if (e.revision !== r.revision) gaps.push({ item: e.item, revision: r.revision, at: e.at });
      last.delete(e.item);
    }
  }
  return gaps;
}

export function readTrace() {
  try {
    return JSON.parse(sessionStorage.getItem(KEY) ?? '[]');
  } catch {
    return [];
  }
}

export function clearTrace() {
  try {
    sessionStorage.removeItem(KEY);
  } catch {
    // bỏ qua
  }
}

export function trace(step, fields = {}) {
  const entry = { at: new Date().toISOString(), step, ...fields };
  try {
    sessionStorage.setItem(KEY, JSON.stringify(appendEntry(readTrace(), entry)));
  } catch {
    // Không lưu được (chế độ riêng tư): vẫn in ra console.
  }
  console.debug('[lesson-trace]', entry);
}
