// Reading Studio (Coach đợt 6): dựng đoạn văn từ các câu đã lưu (khuôn bài đọc v2). Furigana tách
// phần kana đầu và đuôi (okurigana) để chỉ ghi cách đọc trên chữ Hán; mỗi từ là một nút tra nghĩa;
// mẫu ngữ pháp sếp đang học được gạch chân. Bài khuôn v1 không có câu: giao diện ẩn các tính năng này.
// Không gọi AI: mọi chữ đều lấy từ bài đã lưu và kho.

import { kataToHira } from './sentence-ruby.js';

const KANJI = /[㐀-鿿々〆]/;

export const MODES = [
  ['study', 'Học'],
  ['exam', 'Luyện thi'],
];

/**
 * Furigana của một từ: `[{ text, rt? }]`, chỉ phần có chữ Hán mang `rt`. Phần kana trùng ở đầu và
 * cuối (食べました / たべました → 食 + べました) không ghi lại cách đọc. Không có chữ Hán hoặc cách
 * đọc thì trả nguyên từ.
 */
export function wordRuby(surface, reading) {
  const s = Array.from(String(surface ?? ''));
  const r = Array.from(kataToHira(String(reading ?? '')).trim());
  if (!s.some((c) => KANJI.test(c)) || r.length === 0) return [{ text: s.join('') }];
  const hs = Array.from(kataToHira(s.join('')));
  let head = 0;
  while (head < s.length && head < r.length && !KANJI.test(s[head]) && hs[head] === r[head]) head++;
  let tail = 0;
  while (
    tail < s.length - head &&
    tail < r.length - head &&
    !KANJI.test(s[s.length - 1 - tail]) &&
    hs[hs.length - 1 - tail] === r[r.length - 1 - tail]
  )
    tail++;
  const mid = s.slice(head, s.length - tail).join('');
  const rt = r.slice(head, r.length - tail).join('');
  if (!mid || !rt) return [{ text: s.join('') }];
  const out = [];
  if (head) out.push({ text: s.slice(0, head).join('') });
  out.push({ text: mid, rt });
  if (tail) out.push({ text: s.slice(s.length - tail).join('') });
  return out;
}

/** Các khoảng [đầu, cuối) (theo chỉ số chuỗi) của mẫu ngữ pháp trong câu, mẫu dài trước, không chồng. */
export function grammarRanges(ja, grammar) {
  const text = String(ja ?? '');
  const list = [...(grammar ?? [])].filter((g) => g?.core).sort((a, b) => b.core.length - a.core.length);
  const out = [];
  for (const g of list) {
    let from = 0;
    for (;;) {
      const at = text.indexOf(g.core, from);
      if (at < 0) break;
      const end = at + g.core.length;
      if (!out.some((x) => at < x.end && end > x.start)) out.push({ start: at, end, id: g.id, mark: g.mark ?? '' });
      from = end;
    }
  }
  return out.sort((a, b) => a.start - b.start);
}

/**
 * Các đoạn của một câu để dựng: `[{ text, word?, gram? }]`. `word` là chỉ số từ trong
 * `sentence.words` (nút tra nghĩa), `gram` là mẫu ngữ pháp phủ đoạn đó. Từ không khớp câu thì bỏ
 * qua từ đó (câu vẫn hiện đủ). Ghép các `text` lại luôn đúng câu.
 */
export function sentenceSegments(sentence, grammar = []) {
  const ja = String(sentence?.ja ?? '');
  const ranges = grammarRanges(ja, grammar);
  const gramAt = (a, b) => ranges.find((r) => a < r.end && b > r.start) ?? null;
  const out = [];
  const pushGap = (a, b) => {
    // Đoạn không phải từ: tách theo mẫu ngữ pháp để chỉ gạch chân đúng chỗ.
    let pos = a;
    for (const r of ranges) {
      if (r.end <= pos || r.start >= b) continue;
      if (r.start > pos) out.push({ text: ja.slice(pos, r.start) });
      const e = Math.min(r.end, b);
      out.push({ text: ja.slice(Math.max(pos, r.start), e), gram: r });
      pos = e;
    }
    if (pos < b) out.push({ text: ja.slice(pos, b) });
  };
  let pos = 0;
  (sentence?.words ?? []).forEach((w, i) => {
    const surface = w?.surface;
    if (typeof surface !== 'string' || !surface) return;
    const at = ja.indexOf(surface, pos);
    if (at < 0) return;
    if (at > pos) pushGap(pos, at);
    const end = at + surface.length;
    out.push({ text: surface, word: i, gram: gramAt(at, end) });
    pos = end;
  });
  if (pos < ja.length) pushGap(pos, ja.length);
  return out;
}

/** Câu dẫn chứng (chỉ số) của một câu hỏi sau khi nộp, hoặc `null` (bài v1, chưa nộp). */
export function evidenceOf(result, questionId) {
  const e = result?.evidence?.find((x) => x.question_id === questionId);
  return e && Number.isInteger(e.sentence) ? e.sentence : null;
}

/** Các câu dẫn chứng (để tô trong đoạn văn) và câu hỏi dùng chúng: chỉ số câu → số thứ tự câu hỏi. */
export function evidenceMap(result, questions) {
  const m = new Map();
  (questions ?? []).forEach((q, n) => {
    const s = evidenceOf(result, q.id);
    if (s === null) return;
    m.set(s, [...(m.get(s) ?? []), n + 1]);
  });
  return m;
}

/** Đồng hồ luyện thi: «m:ss». */
export function formatClock(ms) {
  const total = Math.max(0, Math.floor((Number(ms) || 0) / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

/** Nhãn ngắn của dấu tô một từ hay mẫu. */
export function markLabel(mark) {
  if (mark === 'focus') return 'Đang học';
  if (mark === 'learned') return 'Đã học';
  return '';
}
