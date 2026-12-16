// Phần dạy kèm trong lúc học (đợt 2 của docs/coach-plan.md): câu ví dụ sau khi trả lời sai, nhãn chế độ
// của câu, khối giảng lại khi Coach can thiệp, từ chứa chữ ở mặt sau thẻ kanji. Hàm thuần, không gọi AI:
// mọi thứ lấy từ dữ liệu máy chủ đã gửi kèm câu.

/** Ba chế độ của một câu: học mới (có dẫn dắt), ôn (ngắn), Coach can thiệp (sai lặp lại ở nhiều ngày). */
export const MODE_LABELS = {
  new: 'Học mới',
  review: 'Ôn',
  intervene: 'Coach can thiệp',
};

/** Nhãn chế độ của câu; máy chủ cũ không gửi `mode` thì không hiện nhãn. */
export function modeOf(card) {
  const key = card?.mode;
  return key && MODE_LABELS[key] ? { key, label: MODE_LABELS[key] } : null;
}

/**
 * Lúc nào có lượt ôn kế tiếp. Thẻ hẹn trong một ngày được gom từ đầu ngày, nên với ngày khác chỉ nói
 * ngày; giờ chỉ nói khi thẻ quay lại ngay trong hôm nay.
 */
export function nextDueText(iso, now = new Date()) {
  const d = new Date(iso);
  const midnight = (t) => new Date(t.getFullYear(), t.getMonth(), t.getDate());
  const days = Math.round((midnight(d) - midnight(now)) / 86400000);
  const two = (n) => String(n).padStart(2, '0');
  if (days <= 0) return `Thẻ kế tiếp quay lại lúc ${two(d.getHours())}:${two(d.getMinutes())} hôm nay.`;
  const date = `${two(d.getDate())}/${two(d.getMonth() + 1)}`;
  return days === 1 ? `Lượt ôn kế tiếp: ngày mai (${date}).` : `Lượt ôn kế tiếp: ngày ${date}.`;
}

/** Câu ví dụ đã lưu của từ (câu đầu tiên), hoặc null. */
export function exampleOf(card) {
  const ex = card?.word?.examples?.[0];
  return ex && ex.text ? ex : null;
}

/**
 * Câu ví dụ hiện dưới đáp án đúng sau khi trả lời sai (hoặc xem đáp án) ở câu chọn nghĩa / gõ cách đọc.
 * Thẻ lật đã có ví dụ ở mặt sau; bài ngữ pháp có lời phản hồi riêng.
 */
export function wrongExample(card, feedback) {
  if (!feedback || feedback.correct || card?.grammar) return null;
  return exampleOf(card);
}

/** Nghĩa tiếng Việt của từ (hoặc tiếng Anh tạm). */
function meaningsOf(entry) {
  const vi = entry?.meanings_vi?.value;
  if (Array.isArray(vi) && vi.length) return { text: vi.join('; '), provisional: false };
  const gloss = entry?.gloss_vi?.value?.trim();
  if (gloss) return { text: gloss, provisional: false };
  const en = entry?.meanings ?? [];
  return en.length ? { text: en.slice(0, 3).join('; '), provisional: true } : null;
}

/**
 * Khối «giảng lại» sau khi trả lời một câu Coach can thiệp, bằng dữ liệu đã lưu. Vòng đầu (`restate`)
 * nhắc lại lời giảng: từ thì cách đọc, nghĩa, câu ví dụ; chữ Hán thì Hán Việt, nghĩa, mẹo nhớ; ngữ pháp
 * thì giải thích đầy đủ (GrammarCard tự mở). Đọc lại mà vẫn sai thì vòng sau đổi cách (`alternate`): từ
 * thì tách từng chữ Hán; chữ Hán thì các từ chứa chữ; ngữ pháp thì cách giảng khác nếu đã có.
 * Trả null khi không phải câu can thiệp.
 */
export function reteachOf(card, feedback) {
  if (!feedback || card?.mode !== 'intervene') return null;
  const iv = card.intervene ?? {};
  const note = iv.note ?? '';
  // Phân nhánh theo kết quả (nhanxet 14/12/2026, mục 7): tự trả lời đúng thì ghi nhận, không giảng lại
  // điều sếp vừa làm đúng; đúng nhờ gợi ý thì củng cố ngắn; sai hay xem đáp án mới giảng lại chi tiết.
  const head = card.word?.written ?? card.kanji?.literal ?? '';
  // «Em đoán thôi» hay gợi ý đã lộ đáp án: chưa phải tự nhớ, giảng lại như câu sai.
  const remembered = Boolean(feedback.correct && !feedback.gaveUp && !feedback.guessed && !feedback.hintRevealed);
  if (remembered && !(feedback.hintsUsed > 0)) {
    return {
      kind: 'affirm',
      note,
      title: 'Lần này sếp đã tự nhớ được',
      text: head
        ? `Trước đây sếp gặp khó với ${head}, lần này sếp trả lời đúng mà không cần gợi ý. Em sẽ đối chiếu ở lần ôn sau, khi đủ khoảng nghỉ, rồi mới coi là đã vững.`
        : 'Lần này sếp trả lời đúng mà không cần gợi ý. Em sẽ đối chiếu ở lần ôn sau, khi đủ khoảng nghỉ, rồi mới coi là đã vững.',
    };
  }
  const brief = remembered;
  const alternate = !brief && iv.method === 'alternate';
  const title = brief ? 'Củng cố ngắn' : alternate ? 'Em giảng theo cách khác' : 'Em giảng lại';
  if (card.grammar) {
    const g = card.grammar;
    const alt = alternate ? (g.explanation_alt?.value ?? '') : '';
    return { kind: 'grammar', note, title, alternate, explanation: alt || (g.explanation_vi?.value ?? '') };
  }
  if (card.kanji) {
    const k = card.kanji;
    return {
      kind: 'kanji',
      note,
      title,
      alternate,
      head: k.literal,
      hanViet: studyHanViet(k).text,
      meaning: meaningsOf(k),
      mnemonic: alternate || brief ? '' : (k.mnemonic?.value ?? ''),
      words: alternate ? (k.words ?? []).slice(0, 4) : [],
    };
  }
  if (card.word) {
    const w = card.word;
    return {
      kind: 'word',
      note,
      title: alternate && iv.parts?.length ? 'Em giảng theo cách khác: tách từng chữ Hán' : title,
      alternate,
      head: w.written,
      reading: w.reading && w.reading !== w.written ? w.reading : '',
      meaning: meaningsOf(w),
      example: brief ? null : exampleOf(card),
      parts: alternate ? (iv.parts ?? []) : [],
    };
  }
  return null;
}

/** Chia chữ viết của từ để tô chữ Hán đang học: [{ text, hit }]. */
export function highlightLiteral(written, literal) {
  const text = String(written ?? '');
  if (!literal || !text.includes(literal)) return [{ text, hit: false }];
  const out = [];
  for (const [i, part] of text.split(literal).entries()) {
    if (i > 0) out.push({ text: literal, hit: true });
    if (part) out.push({ text: part, hit: false });
  }
  return out;
}

/**
 * Âm Hán Việt của chữ để hiện khi học. Âm chỉ do AI điền (không có trong Unihan, ví dụ chữ Nhật tạo như
 * 働) không hiện khi học, để không bị nhớ như kiến thức chuẩn; vẫn xem và sửa được ở trang chữ Hán.
 * Trả { text, unverified }: `text` rỗng khi không có âm để hiện. Máy chủ cũ không gửi cờ thì hiện như cũ.
 */
export function studyHanViet(kanji) {
  const list = kanji?.han_viet ?? [];
  if (!list.length) return { text: '', unverified: false };
  if (kanji.han_viet_verified === false) return { text: '', unverified: true };
  return { text: list.join(', '), unverified: false };
}

/** Cách đọc của chữ trong một từ: «ガク → がっ» khi biến âm, không thì chỉ phần đọc trong từ. */
export function inWordReading(w) {
  if (!w?.kanji_reading) return '';
  return w.kanji_reading_base ? `${w.kanji_reading_base} → ${w.kanji_reading}` : w.kanji_reading;
}

/**
 * Nhận xét Lingora Coach cho buổi vừa xong (mẫu 6 của docs/coach-mau.md): nhận định mới nhất của sự kiện
 * «sau buổi học» được tạo từ lúc buổi bắt đầu. Không có thì null (màn kết thúc không hiện khối này).
 */
export function sessionInsight(insights, since) {
  const t0 = Date.parse(since ?? '');
  if (!Number.isFinite(t0)) return null;
  const items = Array.isArray(insights?.items) ? insights.items : [];
  return (
    items.find((i) => i?.event === 'session' && i.text && Date.parse(i.created_at ?? '') >= t0) ?? null
  );
}

/** Số lần hỏi lại nhận xét của Coach ở màn kết thúc, và khoảng cách giữa hai lần (ms). */
export const COACH_POLL_TRIES = 6;
export const COACH_POLL_MS = 5000;
