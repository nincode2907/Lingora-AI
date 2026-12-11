// Ticket #54: không còn dấu «» trong chữ hiển thị cho người học, cả ở giao diện lẫn chuỗi máy chủ
// sinh ra. Chú thích trong mã không tính. Chữ đã lưu và chữ AI viết được đổi lúc hiển thị
// (`plainQuotesDeep` trong api.js), nên không quét CSDL.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { guillemetLines, replaceGuillemets } from './visible-text.js';

const here = fileURLToPath(new URL('.', import.meta.url));
// Bộ quét và chính test này nói về dấu «» nên được bỏ qua.
const SKIP = new Set(['visible-text.js', 'guillemets.test.js']);

function walk(dir, exts, out = []) {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) walk(p, exts, out);
    // Tệp test không hiện cho người học (và có dữ liệu thử chứa «»).
    else if (exts.some((e) => p.endsWith(e)) && !SKIP.has(f) && !f.endsWith('.test.js')) out.push(p);
  }
  return out;
}

function offenders(dir, exts) {
  const out = [];
  for (const p of walk(dir, exts)) {
    const src = readFileSync(p, 'utf8');
    for (const l of guillemetLines(src, p)) out.push(`${relative(join(here, '..', '..'), p)}:${l}`);
  }
  return out;
}

test('giao diện (web/src) không còn «» ngoài chú thích', () => {
  assert.deepEqual(offenders(here, ['.js', '.svelte']), []);
});

test('chuỗi của máy chủ (server/src) không còn «» ngoài chú thích', () => {
  assert.deepEqual(offenders(join(here, '..', '..', 'server', 'src'), ['.rs']), []);
});

test('bộ quét: chú thích được giữ, chuỗi và chữ giao diện bị bắt', () => {
  const js = "// «chú thích»\nconst a = 'chữ «x»'; /* «b» */\nconst u = 'http://a'; const c = \"«y»\";";
  assert.deepEqual(guillemetLines(js, 'a.js'), [2, 3]);
  assert.equal(
    replaceGuillemets(js, 'a.js'),
    "// «chú thích»\nconst a = 'chữ “x”'; /* «b» */\nconst u = 'http://a'; const c = \"“y”\";",
  );
  const svelte = '<script>\n  // «c»\n  const t = `«t»`;\n</script>\n<!-- «ghi chú» -->\n<p>Bấm «Dịch»</p>\n<style>/* «s» */</style>';
  assert.deepEqual(guillemetLines(svelte, 'a.svelte'), [3, 6]);
  const rs = "/// «doc»\nlet q = '\"'; let s = \"«x»\"; // «c»\nlet r = r#\"«raw»\"#; fn f<'a>(x: &'a str) {}";
  assert.deepEqual(guillemetLines(rs, 'a.rs'), [2, 3]);
});
