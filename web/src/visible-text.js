// Tách mã nguồn thành đoạn "chữ có thể hiện ra" và đoạn chú thích, để kiểm (và đổi) dấu «» trong chữ
// hiển thị cho người học mà không đụng chú thích trong mã (ticket #54). Dùng cho test quét
// (`guillemets.test.js`); app không import tệp này.
//
// Bộ tách gần đúng, đủ cho mã của dự án:
//   - JS (và phần <script> của .svelte): chú thích // và /* */ là chú thích; chuỗi '…', "…", `…`
//     là chữ; phần mã còn lại cũng tính là chữ (an toàn: thà báo thừa còn hơn bỏ sót).
//   - Phần giao diện của .svelte: <!-- … --> là chú thích, còn lại là chữ; <style> bỏ qua chú thích CSS.
//   - Rust: // (kể cả /// và //!) và /* */ là chú thích; ký tự '"' không mở chuỗi.

/** Danh sách `[start, end, isComment]` theo thứ tự, phủ kín `src` từ `from` tới `to`. */
function lexC(src, from, to, { rust = false } = {}) {
  const out = [];
  let i = from;
  let segStart = from;
  const push = (end, isComment) => {
    if (end > segStart) out.push([segStart, end, isComment]);
    segStart = end;
  };
  while (i < to) {
    const c = src[i];
    const n = src[i + 1];
    if (c === '/' && n === '/') {
      push(i, false);
      let j = src.indexOf('\n', i);
      if (j < 0 || j > to) j = to;
      push(j, true);
      i = j;
      continue;
    }
    if (c === '/' && n === '*') {
      push(i, false);
      let j = src.indexOf('*/', i + 2);
      j = j < 0 || j + 2 > to ? to : j + 2;
      push(j, true);
      i = j;
      continue;
    }
    if (rust && c === '\'') {
      // Ký tự: 'x', '\n', '\'', '"', '\u{..}'. Lifetime ('a) thì bỏ qua dấu nháy.
      const m = /^'(?:\\u\{[0-9a-fA-F]+\}|\\.|[^\\'])'/u.exec(src.slice(i, i + 12));
      i += m ? m[0].length : 1;
      continue;
    }
    if (rust && (c === 'r' || (c === 'b' && n === 'r')) && /^b?r#*"/.test(src.slice(i, i + 40)) && !/[A-Za-z0-9_]/.test(src[i - 1] ?? '')) {
      const m = /^b?r(#*)"/.exec(src.slice(i, i + 40));
      const close = `"${m[1]}`;
      let j = src.indexOf(close, i + m[0].length);
      i = j < 0 ? to : j + close.length;
      continue;
    }
    if (c === '"' || (!rust && (c === '\'' || c === '`'))) {
      let j = i + 1;
      while (j < to && src[j] !== c) {
        if (src[j] === '\\') j += 1;
        j += 1;
      }
      i = j + 1;
      continue;
    }
    i += 1;
  }
  push(to, false);
  return out;
}

/** Chia một tệp .svelte: script (JS), style (CSS) và phần giao diện. */
function lexSvelte(src) {
  const out = [];
  const re = /<(script|style)\b[^>]*>([\s\S]*?)<\/\1>/g;
  let pos = 0;
  const markup = (from, to) => {
    let i = from;
    while (i < to) {
      const a = src.indexOf('<!--', i);
      if (a < 0 || a >= to) {
        out.push([i, to, false]);
        return;
      }
      if (a > i) out.push([i, a, false]);
      let b = src.indexOf('-->', a);
      b = b < 0 || b + 3 > to ? to : b + 3;
      out.push([a, b, true]);
      i = b;
    }
  };
  let m;
  while ((m = re.exec(src))) {
    const bodyStart = m.index + m[0].indexOf('>') + 1;
    const bodyEnd = bodyStart + m[2].length;
    markup(pos, bodyStart);
    out.push(...lexC(src, bodyStart, bodyEnd));
    pos = bodyEnd;
  }
  markup(pos, src.length);
  return out;
}

/** Các đoạn `[start, end, isComment]` của tệp theo đuôi tên (`.js`, `.svelte`, `.rs`). */
export function segments(src, path) {
  if (path.endsWith('.svelte')) return lexSvelte(src);
  if (path.endsWith('.rs')) return lexC(src, 0, src.length, { rust: true });
  return lexC(src, 0, src.length);
}

/** Các dòng (đánh số từ 1) có «» nằm ngoài chú thích. */
export function guillemetLines(src, path) {
  const lines = new Set();
  for (const [a, b, comment] of segments(src, path)) {
    if (comment) continue;
    for (let i = a; i < b; i++) {
      if (src[i] === '«' || src[i] === '»') lines.add(src.slice(0, i).split('\n').length);
    }
  }
  return [...lines].sort((x, y) => x - y);
}

/** Đổi «» thành “” ở mọi đoạn không phải chú thích (chú thích giữ nguyên). */
export function replaceGuillemets(src, path) {
  let out = '';
  for (const [a, b, comment] of segments(src, path)) {
    const part = src.slice(a, b);
    out += comment ? part : part.replace(/«/g, '“').replace(/»/g, '”');
  }
  return out;
}
