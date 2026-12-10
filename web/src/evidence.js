// Bằng chứng tiến bộ hằng tuần (Mốc 5): tô các mục trong đoạn văn và ghi số liệu trước–sau của
// từng mục (máy chủ lấy từ nhật ký). Tách khỏi giao diện để kiểm bằng `node --test`.

/**
 * Chia đoạn văn thành các phần, phần trùng một mục (chữ viết) được đánh dấu `mark`. Mục dài khớp
 * trước (学生 trước 学). Trả mảng `{ text, mark }`.
 */
export function highlight(body, words) {
  const list = [...new Set((words ?? []).filter((w) => w && w.length))].sort((a, b) => b.length - a.length);
  const out = [];
  let plain = '';
  let i = 0;
  while (i < body.length) {
    const w = list.find((x) => body.startsWith(x, i));
    if (w) {
      if (plain) out.push({ text: plain, mark: false });
      plain = '';
      out.push({ text: w, mark: true });
      i += w.length;
    } else {
      plain += body[i];
      i += 1;
    }
  }
  if (plain) out.push({ text: plain, mark: false });
  return out;
}

function ddmm(day) {
  if (!day) return '';
  const [, m, d] = day.split('-');
  return `${d}/${m}`;
}

/** «chưa học trước 08/12 → 6 lượt, nhớ 5 · lịch giãn 9 ngày · vững». */
export function evidenceLine(e) {
  const before =
    e.answers_before > 0 ? `${e.answers_before} lượt trước tuần đó` : `chưa học trước ${ddmm(e.first_day)}`;
  return `${before} → ${e.answers_now} lượt, nhớ ${e.correct_now} · lịch giãn ${e.interval_days} ngày · ${e.status}`;
}
