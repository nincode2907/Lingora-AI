// Cách đọc của câu ví dụ trên thẻ: furigana từng chữ (<ruby>) khi câu lưu kèm cách đọc theo từng
// thành phần (`tokens`), không thì một dòng kana cho cả câu (`reading`). Không có cách đọc đã lưu
// thì không hiện gì thêm (không gọi AI).

/** Katakana → hiragana (cách đọc từ bộ tách từ thường viết bằng katakana). */
export function kataToHira(s) {
  return String(s ?? '').replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
}

// Đoạn cần furigana: chữ Hán, và chữ số đi liền (8時 đọc はちじ).
const RUN = /[㐀-鿿々〆0-9０-９]+/g;
const NOT_READ = /[\s、。，．,.!?！？「」『』（）()・…〜~＿_：:]/g;

/** Chữ kana để so khớp: hiragana, bỏ dấu câu và khoảng trắng. */
function bare(s) {
  return kataToHira(s).replace(NOT_READ, '');
}

function escapeRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/**
 * Cách đọc từng cụm chữ Hán của `text` khi cả `text` đọc là `reading`: phần kana làm mốc. Trả danh sách
 * cách đọc theo thứ tự cụm, hoặc `null` khi không khớp hay có hơn một cách chia.
 */
function alignRuns(text, reading) {
  const target = bare(reading);
  const build = (group) => {
    let re = '^';
    let pos = 0;
    for (const m of text.matchAll(RUN)) {
      re += escapeRe(bare(text.slice(pos, m.index))) + group;
      pos = m.index + m[0].length;
    }
    return new RegExp(`${re}${escapeRe(bare(text.slice(pos)))}$`).exec(target);
  };
  const lazy = build('(.+?)');
  const greedy = build('(.+)');
  if (!lazy || !greedy) return null;
  const a = lazy.slice(1);
  return a.every((x, i) => x === greedy[i + 1]) ? a : null;
}

/**
 * Cách đọc các cụm chữ Hán của một thành phần. `reading` là cách đọc của dạng từ điển `base`, còn chữ
 * trong câu (`surface`) có thể đã chia: 変わり có base 変わる, かわる. Chỉ lấy phần đọc của chữ Hán.
 */
function tokenRuns(t) {
  const runs = t.surface.match(RUN) ?? [];
  if (runs.length === 0) return [];
  const base = typeof t.base === 'string' && t.base ? t.base : t.surface;
  const baseRuns = base.match(RUN) ?? [];
  if (!t.reading || runs.some((r, i) => r !== baseRuns[i])) return null;
  return alignRuns(base, t.reading)?.slice(0, runs.length) ?? null;
}

/** Phần câu nằm ngoài mọi thành phần: có chữ Hán thì chưa biết cách đọc. */
function gapRuns(s) {
  return s.match(RUN) ? null : [];
}

/**
 * Các đoạn của câu để dựng `<ruby>`, mỗi thành phần một đoạn: `{ text, rt? }`, hoặc `{ text, parts }`
 * khi trong một từ chỉ vài chữ có furigana (変わり → 変/か + わり). Furigana chỉ đặt trên chữ Hán và phải
 * ghép lại đúng cách đọc đã lưu của cả câu; không chắc thì trả `null`, khi đó dùng [`readingLine`].
 */
export function rubySegments(sentence) {
  const text = sentence?.text;
  const tokens = sentence?.tokens;
  if (typeof text !== 'string' || !Array.isArray(tokens) || tokens.length === 0) return null;
  // Vị trí từng thành phần trong câu; phần ngoài thành phần (dấu câu) là đoạn riêng.
  let pieces = [];
  let pos = 0;
  for (const t of tokens) {
    const surface = t?.surface;
    if (typeof surface !== 'string' || surface === '') return null;
    const at = text.indexOf(surface, pos);
    if (at < 0) return null;
    if (at > pos) pieces.push({ text: text.slice(pos, at), runs: gapRuns(text.slice(pos, at)) });
    pieces.push({ text: surface, runs: tokenRuns(t) });
    pos = at + surface.length;
  }
  if (pos < text.length) pieces.push({ text: text.slice(pos), runs: gapRuns(text.slice(pos)) });
  const whole = typeof sentence.reading === 'string' ? bare(sentence.reading) : '';
  const known = pieces.every((p) => p.runs);
  const read = (p) => {
    let i = 0;
    return bare(p.text.replace(RUN, () => p.runs[i++]));
  };
  if (!known || (whole && pieces.map(read).join('') !== whole)) {
    const all = whole ? alignRuns(text, whole) : null;
    if (!all) return null;
    pieces = splitByRuns(text, pieces, all);
  }
  const out = pieces.map(toSegment);
  return out.some((s) => s.rt || s.parts) ? out : null;
}

/** Gán cách đọc theo cả câu (`all`) vào từng thành phần; cụm chữ Hán vắt qua hai thành phần thì gộp. */
function splitByRuns(text, pieces, all) {
  const spans = [...text.matchAll(RUN)].map((m, i) => ({ start: m.index, end: m.index + m[0].length, rt: all[i] }));
  const out = [];
  let start = 0;
  let end = 0;
  for (const p of pieces) {
    end += p.text.length;
    if (spans.some((s) => s.start < end && s.end > end)) continue;
    out.push({ text: text.slice(start, end), runs: spans.filter((s) => s.start >= start && s.end <= end).map((s) => s.rt) });
    start = end;
  }
  return out;
}

function toSegment({ text, runs }) {
  if (runs.length === 0) return { text };
  const parts = [];
  let pos = 0;
  [...text.matchAll(RUN)].forEach((m, i) => {
    if (m.index > pos) parts.push({ text: text.slice(pos, m.index) });
    parts.push({ text: m[0], rt: runs[i] });
    pos = m.index + m[0].length;
  });
  if (pos < text.length) parts.push({ text: text.slice(pos) });
  return parts.length === 1 ? parts[0] : { text, parts };
}

/** Dòng kana của cả câu (chỉ khi đã lưu và khác chữ viết), hoặc `null`. */
export function readingLine(sentence) {
  const r = typeof sentence?.reading === 'string' ? sentence.reading.trim() : '';
  if (!r || r === String(sentence?.text ?? '').trim()) return null;
  return r;
}

/**
 * Từ hỗ trợ sếp chưa học trong một câu (máy chủ điền theo hồ sơ người học, Knowledge-aware Content):
 * mỗi dòng gồm chữ (dạng từ điển), cách đọc (khi khác chữ viết), nghĩa và ghi chú nguồn. Không có thì
 * mảng rỗng.
 */
export function supportLines(words) {
  if (!Array.isArray(words)) return [];
  return words
    .filter((w) => w && typeof (w.written || w.surface) === 'string')
    .map((w) => {
      const text = w.written || w.surface;
      const reading = kataToHira(w.reading ?? '').trim();
      const origin = w.meaning?.origin ?? '';
      return {
        text,
        surface: w.surface || text,
        reading: reading && reading !== kataToHira(text) ? reading : '',
        meaning: w.meaning?.value ?? '',
        note: supportNote(w, origin),
      };
    });
}

/** Ghi chú nguồn của một từ hỗ trợ: từ ngoài danh sách học lấy nghĩa JMdict (tiếng Anh). */
function supportNote(w, origin) {
  if (!w.meaning) return w.item_id == null ? 'chưa có trong kho' : '';
  if (origin === 'jmdict') return 'ngoài danh sách học, nghĩa JMdict tiếng Anh';
  if (origin === 'en') return 'tiếng Anh, tạm';
  if (origin === 'ai') return 'AI điền';
  return '';
}

/** Đánh dấu đoạn ruby trùng một từ hỗ trợ (gạch chân chấm ở giao diện). */
export function markSupport(segments, words) {
  if (!Array.isArray(segments)) return segments;
  const set = new Set(supportLines(words).map((l) => l.surface));
  if (set.size === 0) return segments;
  return segments.map((s) => (set.has(s.text) ? { ...s, support: true } : s));
}

/**
 * Tách `text` thành các đoạn `[{ text, gloss? }]`: đoạn trùng một từ hỗ trợ mang `gloss` (một dòng của
 * [`supportLines`]) để giao diện gạch chân và hiện chú thích ngay trên chữ khi rê chuột hay nhấn giữ.
 * Từ dài khớp trước, các đoạn không chồng nhau. Không có từ hỗ trợ thì cả câu là một đoạn.
 */
export function glossSegments(text, words) {
  const s = String(text ?? '');
  const lines = supportLines(words).filter((l) => l.surface);
  if (!s || lines.length === 0) return [{ text: s }];
  const byLen = [...lines].sort((a, b) => b.surface.length - a.surface.length);
  const taken = [];
  for (const l of byLen) {
    let from = 0;
    for (;;) {
      const at = s.indexOf(l.surface, from);
      if (at < 0) break;
      const end = at + l.surface.length;
      if (!taken.some((t) => at < t.end && end > t.start)) taken.push({ start: at, end, gloss: l });
      from = end;
    }
  }
  if (taken.length === 0) return [{ text: s }];
  taken.sort((a, b) => a.start - b.start);
  const out = [];
  let pos = 0;
  for (const t of taken) {
    if (t.start > pos) out.push({ text: s.slice(pos, t.start) });
    out.push({ text: s.slice(t.start, t.end), gloss: t.gloss });
    pos = t.end;
  }
  if (pos < s.length) out.push({ text: s.slice(pos) });
  return out;
}

/** Chú thích của đoạn ruby trùng một từ hỗ trợ (cho câu có furigana), hoặc `null`. */
export function glossOf(surface, words) {
  return supportLines(words).find((l) => l.surface === surface) ?? null;
}
