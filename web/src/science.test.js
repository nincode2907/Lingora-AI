import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  METHODS,
  PLANNED,
  SOURCES,
  EVIDENCE,
  CATEGORIES,
  HONESTY_NOTE,
  VERIFIED_ON,
  VERIFIED_VIA,
  SITUATIONS,
  DISPLAY_KEY,
  DISPLAY_MODES,
  DEFAULT_DISPLAY,
  fill,
  methodById,
  methodsFor,
  whyHere,
  readDisplay,
  writeDisplay,
  byCategory,
  sourcesOf,
  doiUrl,
  evidenceLabel,
} from './science.js';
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
    assert.ok(['review', 'quick', 'progress', 'roadmap', 'grammar'].includes(name), `${m.id}: màn ${name}`);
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

// --- Learning Method Registry dùng chung (server/science/methods.json) ---

const registry = JSON.parse(readFileSync(new URL('../../server/science/methods.json', import.meta.url), 'utf8'));

test('registry JSON có đúng hình dạng cấp cao và science.js xuất lại đúng dữ liệu đó', () => {
  assert.deepEqual(Object.keys(registry).sort(), [
    'categories', 'evidence', 'honesty_note', 'methods', 'sources', 'teaching_skills', 'teaching_skills_note', 'verified_on', 'verified_via',
  ]);
  assert.equal(VERIFIED_ON, registry.verified_on);
  assert.equal(VERIFIED_VIA, registry.verified_via);
  assert.equal(HONESTY_NOTE, registry.honesty_note);
  assert.deepEqual(EVIDENCE, registry.evidence);
  assert.deepEqual(CATEGORIES, registry.categories);
  assert.deepEqual(SOURCES, registry.sources);
  assert.deepEqual(METHODS, registry.methods);
});

test('mỗi phương pháp có applicable_to hợp lệ, decided_by, rules và why_here khớp từng tình huống', () => {
  const codes = Object.keys(SITUATIONS);
  assert.deepEqual(codes, [
    'today_plan', 'review', 'quick', 'new_item', 'wrong_answer', 'hint', 'confusable_pair', 'roadmap_unit', 'progress', 'coach_advice', 'grammar_lesson',
  ]);
  for (const c of codes) assert.ok(SITUATIONS[c].trim(), `nhãn ${c}`);
  for (const m of METHODS) {
    assert.ok(Array.isArray(m.applicable_to) && m.applicable_to.length > 0, `${m.id}: applicable_to`);
    assert.equal(new Set(m.applicable_to).size, m.applicable_to.length, `${m.id}: applicable_to trùng`);
    for (const s of m.applicable_to) assert.ok(codes.includes(s), `${m.id}: tình huống lạ ${s}`);
    assert.ok(['code', 'ai'].includes(m.decided_by), `${m.id}: decided_by`);
    assert.ok(typeof m.rules === 'string' && m.rules.trim(), `${m.id}: rules`);
    assert.deepEqual(Object.keys(m.why_here).sort(), [...m.applicable_to].sort(), `${m.id}: why_here`);
    for (const [s, text] of Object.entries(m.why_here)) {
      assert.ok(typeof text === 'string' && text.trim(), `${m.id}.why_here.${s} trống`);
      assert.ok(!/\d/.test(text), `${m.id}.why_here.${s}: có chữ số`);
      assert.ok(text.split(/\s+/).length <= 30, `${m.id}.why_here.${s}: quá dài`);
    }
  }
});

test('methodsFor: đúng thứ tự registry, tình huống lạ thì rỗng', () => {
  for (const s of Object.keys(SITUATIONS)) {
    const list = methodsFor(s);
    assert.deepEqual(list, METHODS.filter((m) => m.applicable_to.includes(s)));
  }
  assert.deepEqual(methodsFor('review').map((m) => m.id), ['spaced-repetition', 'active-recall', 'immediate-feedback']);
  assert.deepEqual(methodsFor('hint').map((m) => m.id), ['hint-ladder']);
  assert.deepEqual(methodsFor('khong-co'), []);
  assert.deepEqual(methodsFor(), []);
});

test('whyHere: câu lý do theo tình huống, nhận object hoặc id; không áp dụng thì rỗng', () => {
  const m = methodById('hint-ladder');
  assert.equal(whyHere(m, 'hint'), m.why_here.hint);
  assert.equal(whyHere('hint-ladder', 'hint'), m.why_here.hint);
  assert.equal(whyHere(m, 'review'), '');
  assert.equal(whyHere('khong-co', 'hint'), '');
  assert.equal(whyHere(null, 'hint'), '');
});

function fakeStorage(init = {}) {
  const data = { ...init };
  return { data, getItem: (k) => (k in data ? data[k] : null), setItem: (k, v) => void (data[k] = String(v)) };
}

test('tuỳ chọn hiển thị: ba chế độ, mặc định “tối giản”, giá trị lạ về mặc định', () => {
  assert.deepEqual(DISPLAY_MODES.map((m) => m.value), ['hide', 'minimal', 'detail']);
  assert.deepEqual(DISPLAY_MODES.map((m) => m.label), ['Ẩn trong bài học', 'Tối giản — chỉ hiện khi phù hợp', 'Chi tiết — hiện tên và lý do áp dụng']);
  assert.equal(DEFAULT_DISPLAY, 'minimal');
  assert.equal(DISPLAY_KEY, 'lingora.science.display');
  assert.equal(readDisplay(fakeStorage()), 'minimal');
  assert.equal(readDisplay(fakeStorage({ [DISPLAY_KEY]: 'rac' })), 'minimal');
  assert.equal(readDisplay(null), 'minimal');
  assert.equal(readDisplay(undefined), 'minimal');
  for (const m of DISPLAY_MODES) assert.equal(readDisplay(fakeStorage({ [DISPLAY_KEY]: m.value })), m.value);
});

test('ghi tuỳ chọn: lưu đúng khoá, chuẩn hoá giá trị lạ, chịu được storage lỗi', () => {
  const st = fakeStorage();
  assert.equal(writeDisplay(st, 'detail'), 'detail');
  assert.equal(st.data['lingora.science.display'], 'detail');
  assert.equal(readDisplay(st), 'detail');
  assert.equal(writeDisplay(st, 'hide'), 'hide');
  assert.equal(readDisplay(st), 'hide');
  assert.equal(writeDisplay(st, 'bậy'), 'minimal');
  assert.equal(st.data['lingora.science.display'], 'minimal');
  const broken = {
    getItem() {
      throw new Error('chặn');
    },
    setItem() {
      throw new Error('chặn');
    },
  };
  assert.equal(readDisplay(broken), 'minimal');
  assert.equal(writeDisplay(broken, 'detail'), 'detail');
  assert.equal(writeDisplay(null, 'hide'), 'hide');
});
