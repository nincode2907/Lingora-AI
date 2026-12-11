import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  loadSeries,
  niceMax,
  ticks,
  dayLabel,
  checkpointRows,
  plusOneText,
  plusOneRows,
  signed,
  splitText,
  adviceFor,
  kindsLine,
} from './forecast-view.js';

const fc = {
  ms_per_card: 6000,
  known: [10, 0, 5],
  scenarios: [
    { key: 'good', label: 'Thuận lợi', reviews: [20, 20, 20] },
    { key: 'normal', label: 'Thông thường', reviews: [30, 30, 30] },
    { key: 'hard', label: 'Nhiều lỗi, ôn nhiều', reviews: [40, 40, 40] },
  ],
};

test('đường tải ôn tính theo phút, lịch đã biết đi trước, màu theo kịch bản cố định', () => {
  const s = loadSeries(fc);
  assert.deepEqual(s.map((x) => x.key), ['known', 'normal', 'hard', 'good']);
  assert.deepEqual(s[0].values, [1, 0, 0.5]);
  assert.equal(s[0].dashed, true);
  assert.deepEqual(s[1].values, [3, 3, 3]);
  assert.equal(s[1].color, '#257de0');
  assert.deepEqual(loadSeries(null), []);
});

test('trục tung', () => {
  assert.equal(niceMax(13), 15);
  assert.equal(niceMax(41), 50);
  assert.equal(niceMax(0), 10);
  assert.equal(niceMax(120), 125);
  assert.deepEqual(ticks(20), [0, 5, 10, 15, 20]);
  assert.deepEqual(ticks(30), [0, 10, 20, 30]);
  assert.equal(niceMax(31), 40);
});

test('nhãn ngày qua cuối tháng', () => {
  assert.equal(dayLabel('2026-12-30', 0), '30/12');
  assert.equal(dayLabel('2026-12-30', 3), '02/01');
});

test('bảng tích lũy và câu thêm 1 từ', () => {
  const rows = checkpointRows({
    checkpoints: [
      { days: 30, words: 100, grammar: 25, kanji: 25, avg_minutes: 5.1, peak_minutes: 9.6 },
      { days: 365, words: 1223, grammar: 296, kanji: 296, avg_minutes: 12.1, peak_minutes: 18.5 },
    ],
  });
  assert.equal(rows[0].label, '30 ngày');
  assert.equal(rows[1].label, '1 năm');
  assert.equal(rows[1].total, 1815);
  assert.equal(rows[1].items, kindsLine(1223, 296, 296));
  assert.match(plusOneText({ plus_one_items: 312, plus_one_reviews_per_day: 3.4 }), /thêm 312 mục/);
  assert.match(plusOneText({ plus_one_items: 0 }), /không đổi được gì/);
  assert.equal(plusOneText(null), '');
});

test('lời Coach theo phương án', () => {
  const advice = { options: [{ key: 'opt1', tradeoff: 'Lên nhanh hơn.' }] };
  assert.equal(adviceFor(advice, 'opt1'), 'Lên nhanh hơn.');
  assert.equal(adviceFor(advice, 'opt2'), '');
});

test('phút cần lấy từ máy chủ khi có (kể cả phần thẻ tồn)', () => {
  const s = loadSeries({
    ms_per_card: 6000,
    known: [],
    scenarios: [{ key: 'normal', label: 'Thông thường', reviews: [10], required_minutes: [32], backlog: [90] }],
  });
  assert.deepEqual(s[1].values, [32]);
  assert.deepEqual(s[1].backlog, [90]);
});

test('bảng hiện tại so với thêm 1 từ', () => {
  const sim = {
    base: { checkpoints: [{ days: 30, words: 100, avg_minutes: 10 }, { days: 365, words: 1248, avg_minutes: 14 }] },
    plus_one: { checkpoints: [{ days: 30, words: 125, avg_minutes: 11 }, { days: 365, words: 1560, avg_minutes: 16 }] },
  };
  const rows = plusOneRows(sim);
  assert.equal(rows[0].diff, 25);
  assert.equal(rows[1].label, '1 năm');
  assert.equal(signed(rows[1].diff), '+312');
  assert.equal(signed(0), '0');
  assert.deepEqual(plusOneRows(null), []);
  assert.equal(splitText({ review_minutes_month1: 12, new_minutes_month1: 8 }), '12 phút ôn · 8 phút học mới');
});
