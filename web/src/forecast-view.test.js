import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  loadSeries,
  niceMax,
  ticks,
  dayLabel,
  checkpointRows,
  moreRows,
  examView,
  daysSpan,
  signed,
  splitText,
  adviceFor,
  kindsLine,
  loadVerdict,
  loadNumbers,
  strategyHeadline,
  firstSentence,
  kindBars,
  yearKinds,
  yearBasis,
  todayDiffers,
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

test('bảng tích lũy', () => {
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

test('thêm phút mỗi ngày: được gì và tốn gì', () => {
  const rows = moreRows({
    more_minutes: [
      { extra: 5, minutes: 25, gain: [260, 12, 40], total: 312, hours: 28, days_earlier: 41 },
      { extra: 15, minutes: 35, gain: [700, 30, 0], total: 730, hours: 80, days_earlier: null },
    ],
  });
  assert.deepEqual(rows[0], {
    minutes: 25,
    label: '+5 phút',
    gain: '+312 mục',
    detail: '+260 từ · +12 mẫu · +40 chữ Hán',
    earlier: 'sớm hơn 41 ngày',
    cost: 'thêm khoảng 28 giờ học trong năm',
  });
  // Chưa tính được ngày xong thì không nói sớm hơn.
  assert.equal(rows[1].earlier, '');
  assert.deepEqual(moreRows({ more_minutes: [] }), []);
  assert.deepEqual(moreRows(null), []);
  assert.equal(daysSpan(59), '59 ngày');
  assert.equal(daysSpan(365), 'khoảng 12 tháng');
  assert.equal(signed(0), '0');
  assert.equal(splitText({ review_minutes_month1: 12, new_minutes_month1: 8 }), '12 phút ôn thẻ · 8 phút học mới');
  assert.equal(splitText({ review_minutes_month1: 9, new_minutes_month1: 8, reading_minutes: 3 }), '9 phút ôn thẻ · 8 phút học mới · 3 phút đọc');
});

test('câu kết luận biểu đồ tải: dựa trên thẻ tồn cuối kỳ trước, ngày quá ngân sách sau', () => {
  const sc = (a, b, c, backlog = [0, 0, 0]) => ({
    minutes_per_day: 20,
    scenarios: [
      { key: 'good', label: 'Thuận lợi', over_budget_days: a, end_backlog: backlog[0] },
      { key: 'normal', label: 'Thông thường', over_budget_days: b, end_backlog: backlog[1] },
      { key: 'bad', label: 'Nhiều lỗi', over_budget_days: c, end_backlog: backlog[2] },
    ],
  });
  assert.equal(
    loadVerdict(sc(0, 0, 0)),
    'Nhịp hiện tại vừa sức: cả 3 kịch bản mô phỏng đều làm hết việc đến hạn trong 20 phút mỗi ngày, không để lại thẻ tồn.',
  );
  assert.match(loadVerdict(sc(0, 0, 3)), /^Có ngày cần hơn 20 phút \(“Nhiều lỗi”: 3 ngày\), nhưng các ngày sau làm bù kịp/);
  // Không ngày nào quá 10% ngân sách nhưng thẻ tồn vẫn dồn: không được gọi là vừa sức (nhanxet 7.2).
  assert.match(loadVerdict(sc(0, 0, 0, [10, 49, 80])), /^Chưa vừa sức: .*“Thông thường”: khoảng 49 thẻ/);
  assert.match(loadVerdict(sc(0, 0, 0, [0, 0, 80])), /^Vừa sức ở kịch bản “Thuận lợi”, “Thông thường”; .*“Nhiều lỗi”: khoảng 80 thẻ/);
  assert.equal(loadVerdict(null), '');
});

test('ba con số của một kịch bản: phút học thật, phút cần, thẻ tồn', () => {
  const n = loadNumbers({ completed_minutes: [20, 0, 18], avg_minutes: 23.44, end_backlog: 49 });
  assert.deepEqual(n, { done: 19, need: 23.4, backlog: 49 });
  assert.equal(loadNumbers(null), null);
});

test('strategyHeadline: nói theo phương án được khuyên, không thì theo tín hiệu', () => {
  const options = [
    { key: 'opt0', minutes: 20, current: true },
    { key: 'opt1', minutes: 30, current: false },
  ];
  assert.equal(strategyHeadline({ recommend: 'none' }, options, 'keep'), 'Trước mắt, sếp nên giữ nhịp 20 phút.');
  assert.equal(strategyHeadline({ recommend: 'opt1' }, options, 'increase'), 'Sếp có thể thử nhịp 30 phút mỗi ngày.');
  assert.equal(strategyHeadline({ recommend: 'opt0' }, options, 'ease_backlog'), 'Sếp nên giữ nhịp 20 phút và để thẻ ôn đi trước.');
  assert.equal(strategyHeadline(null, options, 'increase'), 'Sếp có thể thử tăng thời gian học.');
  assert.equal(strategyHeadline(null, [], 'keep'), 'Trước mắt, sếp nên giữ nhịp hiện tại.');
});

test('firstSentence lấy câu đầu', () => {
  assert.equal(firstSentence('Câu một. Câu hai.'), 'Câu một.');
  assert.equal(firstSentence('Không dấu'), 'Không dấu');
  assert.equal(firstSentence('Giá 1.084 từ. Tiếp'), 'Giá 1.084 từ.');
});

test('kindBars: phần hiện tại và phần tăng thêm, thang riêng từng loại', () => {
  const bars = kindBars({ words: 1000, kanji: 500, grammar: 100 }, { words: 1500, kanji: 400, grammar: 100 });
  assert.deepEqual(bars.map((b) => b.key), ['words', 'kanji', 'grammar']);
  assert.equal(bars[0].diff, 500);
  assert.equal(bars[0].extra.toFixed(3), (500 / 1500).toFixed(3));
  assert.equal(bars[1].diff, -100);
  assert.equal(bars[1].extra, 0);
  assert.equal(bars[1].cur, 0.8);
  assert.equal(bars[2].cur, 1);
  assert.deepEqual(kindBars(null, null), []);
});

test('yearKinds đọc mốc cuối', () => {
  const sim = {
    base: { checkpoints: [{ words: 1, kanji: 1, grammar: 1 }, { words: 1084, kanji: 527, grammar: 158 }] },
  };
  assert.deepEqual(yearKinds(sim.base), { words: 1084, kanji: 527, grammar: 158 });
});

test('dòng nhịp dưới ba con số một năm: nhịp đã dùng, ngày nhiều thẻ ôn, và bài hôm nay khi khác', () => {
  const o = { current: true, words_per_day: 3, kanji_per_day: 2, grammar_per_day: 1, squeezed_days: 126 };
  assert.equal(
    yearBasis(o),
    'Với 3 từ, 2 kanji, 1 mẫu ngữ pháp mỗi ngày học, trừ khoảng 126 ngày nhiều thẻ ôn phải học ít hơn.',
  );
  assert.equal(yearBasis({ ...o, kanji_per_day: 0, squeezed_days: 0 }), 'Với 3 từ, 1 mẫu ngữ pháp mỗi ngày học.');
  assert.equal(yearBasis({ words_per_day: 0, kanji_per_day: 0, grammar_per_day: 0 }), '');
  assert.equal(yearBasis(null), '');
  assert.match(todayDiffers(o, { words: 6, kanji: 3, grammar: 1 }), /^Bài hôm nay là 6 từ, 3 kanji, 1 mẫu ngữ pháp vì/);
  assert.match(todayDiffers(o, { words: 0, kanji: 0, grammar: 0 }), /không có mục mới/);
  assert.equal(todayDiffers(o, { words: 3, kanji: 2, grammar: 1 }), '');
  // Nhịp lẻ: «2 ngày 1 mẫu», và ngày không có mẫu nào vẫn đúng kế hoạch.
  const half = { current: true, words_per_day: 4, kanji_per_day: 1, grammar_per_day: 0.5, squeezed_days: 0 };
  assert.equal(yearBasis(half), 'Với 4 từ, 1 kanji mỗi ngày học và 2 ngày 1 mẫu ngữ pháp.');
  assert.equal(todayDiffers(half, { words: 4, kanji: 1, grammar: 0 }), '');
  assert.equal(todayDiffers(half, { words: 4, kanji: 1, grammar: 1 }), '');
  assert.match(todayDiffers(half, { words: 6, kanji: 3, grammar: 1 }), /^Bài hôm nay/);
  assert.equal(kindsLine(3.5, 0.5, 1), '3–4 từ · 2 ngày 1 mẫu · 1 chữ Hán');
  // Phương án khác nhịp đang áp dụng thì không so với bài hôm nay.
  assert.equal(todayDiffers({ ...o, current: false }, { words: 6, kanji: 3, grammar: 1 }), '');
});

test('tính ngược từ ngày thi', () => {
  const exam = {
    days_left: 354,
    minutes: 20,
    line: 'Cần khoảng 45 phút mỗi ngày.',
    minutes_needed: 45,
    minutes_without_kanji: null,
    kinds: [
      { key: 'words', label: 'Từ vựng', learned: 1300, remaining: 4800 },
      { key: 'grammar', label: 'Ngữ pháp', learned: 396, remaining: 396 },
    ],
  };
  const v = examView({ exam });
  assert.equal(v.tryMinutes, 45);
  assert.equal(v.rows[0].text, '1.300/4.800');
  assert.ok(v.rows[0].share > 0.27 && v.rows[0].share < 0.28);
  assert.equal(v.rows[1].done, true);
  // Đang thử đúng số phút đó thì không mời thử nữa; không kịp ở mức nào thì không có số để thử.
  assert.equal(examView({ exam: { ...exam, minutes: 45 } }).tryMinutes, null);
  assert.equal(examView({ exam: { ...exam, minutes_needed: null } }).tryMinutes, null);
  assert.equal(examView({ exam: { ...exam, minutes_needed: null, minutes_without_kanji: 60 } }).tryMinutes, 60);
  assert.equal(examView({ exam: null }), null);
});
