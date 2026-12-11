import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { METHODS, PLANNED, SOURCES, EVIDENCE, CATEGORIES, HONESTY_NOTE, fill, methodById, byCategory, sourcesOf, doiUrl, evidenceLabel } from './science.js';
import { parse } from './router.js';

const brand = JSON.parse(readFileSync(new URL('../../assets/brand/brand.json', import.meta.url), 'utf8'));
const FIXED_LABELS = ['Bằng chứng nghiên cứu mạnh', 'Phụ thuộc bối cảnh', 'Khung lý thuyết', 'Mẹo thực hành'];

test('bộ nhãn mức bằng chứng là bộ cố định bốn nhãn', () => {
  assert.deepEqual(Object.values(EVIDENCE).map((e) => e.label), FIXED_LABELS);
  for (const e of Object.values(EVIDENCE)) assert.ok(e.hint);
});

test('id phương pháp là duy nhất và không trùng id nhóm “đang chuẩn bị”', () => {
  const ids = [...METHODS.map((m) => m.id), ...PLANNED.map((p) => p.id)];
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ids) assert.match(id, /^[a-z][a-z0-9-]*$/, id);
});

test('mỗi phương pháp có đủ trường bắt buộc', () => {
  const categories = CATEGORIES.map((c) => c.value).filter((v) => v !== 'all');
  assert.ok(METHODS.length >= 5);
  for (const m of METHODS) {
    for (const k of ['id', 'name', 'term', 'principle', 'how', 'caveat', 'where']) {
      assert.equal(typeof m[k], 'string', `${m.id}.${k}`);
      assert.ok(m[k].trim(), `${m.id}.${k} trống`);
    }
    assert.ok(categories.includes(m.category), `${m.id}: nhóm ${m.category}`);
    assert.ok(EVIDENCE[m.evidence], `${m.id}: mức bằng chứng ${m.evidence}`);
    assert.ok(FIXED_LABELS.includes(evidenceLabel(m)));
    assert.ok(m.link?.href?.startsWith('#/') && m.link.label, `${m.id}: liên kết`);
    assert.ok(Array.isArray(m.sources), `${m.id}: sources`);
    // Liên kết «áp dụng ở đâu» phải mở đúng một màn có thật.
    const name = parse(m.link.href).name;
    assert.ok(['review', 'quick', 'progress', 'roadmap'].includes(name), `${m.id}: màn ${name}`);
  }
});

test('mọi phương pháp có đủ năm phương pháp đã chốt', () => {
  for (const id of ['spaced-repetition', 'active-recall', 'five-minute-rule', 'progress-tracking', 'goal-chunking']) {
    assert.ok(methodById(id), id);
  }
  assert.equal(methodById('khong-co'), null);
});

test('mọi trích dẫn có cờ verified, ngày tra, DOI và đủ thông tin thư mục', () => {
  const dois = Object.values(SOURCES).map((s) => s.doi);
  assert.equal(new Set(dois).size, dois.length, 'DOI trùng');
  for (const [key, s] of Object.entries(SOURCES)) {
    assert.equal(s.verified, true, `${key}: chưa verified`);
    assert.match(s.verified_on, /^\d{4}-\d{2}-\d{2}$/, `${key}: ngày tra`);
    assert.ok(s.verified_via, `${key}: tra bằng gì`);
    assert.match(s.doi, /^10\.\d{4,9}\/\S+$/, `${key}: DOI`);
    assert.ok(Number.isInteger(s.year) && s.year > 1900, `${key}: năm`);
    for (const k of ['authors', 'title', 'journal', 'volume', 'issue', 'pages']) {
      assert.ok(String(s[k] ?? '').trim(), `${key}.${k}`);
    }
    assert.equal(doiUrl(s.doi), `https://doi.org/${s.doi}`);
  }
});

test('mọi nguồn được phương pháp nhắc đều có trong SOURCES, và mọi nguồn đều được dùng', () => {
  const used = new Set();
  for (const m of METHODS) {
    for (const k of m.sources) {
      assert.ok(SOURCES[k], `${m.id}: nguồn ${k} không có`);
      used.add(k);
    }
    assert.equal(sourcesOf(m).length, m.sources.length);
    const years = sourcesOf(m).map((s) => s.year);
    assert.deepEqual(years, [...years].sort((a, b) => b - a), `${m.id}: năm mới trước`);
  }
  assert.deepEqual([...used].sort(), Object.keys(SOURCES).sort());
});

test('Quy tắc 5 phút là “Mẹo thực hành”, không dẫn nguồn và không nói 5 phút là tối ưu', () => {
  const m = methodById('five-minute-rule');
  assert.equal(m.evidence, 'tip');
  assert.equal(evidenceLabel(m), 'Mẹo thực hành');
  assert.deepEqual(m.sources, []);
  assert.match(m.caveat, /không có nghiên cứu nào nói 5 phút là mức tối ưu/i);
});

test('mức bằng chứng khớp loại nguồn: không “mạnh” khi không có nguồn', () => {
  for (const m of METHODS) {
    if (m.evidence === 'strong') assert.ok(m.sources.length >= 1, m.id);
    if (!m.sources.length) assert.ok(['tip', 'framework'].includes(m.evidence), m.id);
  }
});

test('nhóm “đang chuẩn bị” không có nhãn bằng chứng, nguồn hay nhóm lọc', () => {
  for (const p of PLANNED) {
    assert.ok(p.id && p.name && p.term && p.text, p.id);
    for (const k of ['evidence', 'sources', 'category', 'link']) assert.ok(!(k in p), `${p.id}.${k}`);
  }
});

test('lọc theo nhóm: “Tất cả” giữ đủ, mỗi nhóm có ít nhất một phương pháp', () => {
  assert.equal(byCategory('all').length, METHODS.length);
  assert.equal(byCategory().length, METHODS.length);
  let n = 0;
  for (const c of CATEGORIES.filter((c) => c.value !== 'all')) {
    const l = byCategory(c.value);
    assert.ok(l.length > 0, c.value);
    assert.ok(l.every((m) => m.category === c.value));
    n += l.length;
  }
  assert.equal(n, METHODS.length);
  assert.deepEqual(CATEGORIES.map((c) => c.label), ['Tất cả', 'Trí nhớ', 'Học tập', 'Thói quen']);
});

test('tên thương hiệu trong chữ lấy từ brand.json, không còn dấu {…} thừa', () => {
  assert.equal(fill('{quick} và {growth}, {path}', brand), 'Lingora Quick và Lingora Growth, Lingora Path');
  for (const m of METHODS) {
    const text = fill(m.how, brand);
    assert.ok(!/[{}]/.test(text), `${m.id}: ${text}`);
  }
  assert.match(fill(methodById('five-minute-rule').how, brand), new RegExp(brand.features.quick));
});

test('có một dòng nói thẳng rằng Lingora không phải phương pháp đã được chứng minh', () => {
  assert.match(HONESTY_NOTE, /không phải là phương pháp đã được chứng minh khoa học/);
  for (const m of METHODS) assert.ok(!/đã được chứng minh|chứng minh khoa học/.test(`${m.principle} ${m.how}`), m.id);
});
