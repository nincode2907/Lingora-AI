import test from 'node:test';
import assert from 'node:assert/strict';
import { correctSet, markChoices, normChoice } from './choice-mark.js';

// Ảnh 1 của ticket #54: 間違える, phương án đúng là nghĩa đầu "mắc lỗi; làm sai" (chính nó có "; ").
const OPTIONS = ['có thể nhìn thấy; hiện ra trước mắt', 'thay đổi; biến đổi', 'như thế; như vậy', 'mắc lỗi; làm sai'];

test('nghĩa chứa "; " vẫn được tô là đáp án đúng khi máy chủ gửi danh sách', () => {
  const fb = {
    correct: false,
    expected: 'mắc lỗi; làm sai; nhầm lẫn',
    expectedList: ['mắc lỗi; làm sai', 'nhầm lẫn'],
    given: 'như thế; như vậy',
  };
  const { marks, missing } = markChoices(OPTIONS, fb);
  assert.deepEqual(marks, ['dim', 'dim', 'wrong', 'right']);
  assert.equal(missing, '');
});

test('máy chủ cũ (chỉ có chuỗi expected): so cả chuỗi lẫn từng mảnh', () => {
  const fb = { correct: false, expected: 'mắc lỗi; làm sai', given: 'thay đổi; biến đổi' };
  assert.deepEqual(markChoices(OPTIONS, fb).marks, ['dim', 'wrong', 'dim', 'right']);
  const one = { correct: false, expected: 'con chó; chó', given: 'x' };
  assert.deepEqual(markChoices(['chó', 'mèo'], one).marks, ['right', 'dim']);
});

test('không phân biệt hoa thường và khoảng trắng hai đầu (giống check_choice)', () => {
  const fb = { correct: false, expected: 'Sai', expectedList: ['  Mắc Lỗi  '], given: 'b' };
  assert.deepEqual(markChoices(['mắc lỗi', 'b'], fb).marks, ['right', 'wrong']);
  assert.equal(normChoice('  ABC '), 'abc');
  assert.ok(correctSet({ expected: ' X ' }).has('x'));
});

test('không phương án nào khớp thì trả đáp án đúng để hiện thành dòng riêng', () => {
  const fb = { correct: false, expected: 'mắc lỗi; làm sai; nhầm lẫn', given: 'như thế; như vậy' };
  const { marks, missing } = markChoices(['như thế; như vậy', 'khác hẳn'], fb);
  assert.deepEqual(marks, ['wrong', 'dim']);
  assert.equal(missing, 'mắc lỗi; làm sai; nhầm lẫn');
});

test('trả lời đúng: chỉ phương án đúng được tô, không có dòng đáp án', () => {
  const fb = { correct: true, expected: 'a', expectedList: ['a'], given: 'a' };
  assert.deepEqual(markChoices(['a', 'b'], fb), { marks: ['right', 'dim'], missing: '' });
});

test('"Tính là đúng" (sếp sửa kết quả): phương án đã chọn cũng thành đúng', () => {
  const fb = { correct: true, expected: 'a', expectedList: ['a'], given: 'b' };
  assert.deepEqual(markChoices(['a', 'b', 'c'], fb).marks, ['right', 'right', 'dim']);
});

test('chưa chấm thì không tô gì', () => {
  assert.deepEqual(markChoices(['a', 'b'], null), { marks: ['', ''], missing: '' });
});

test('ngoặc «» và “” coi như nhau khi so (chữ máy chủ đã đổi ngoặc lúc hiển thị)', () => {
  const fb = { correct: false, expected: 'nghĩa “a”', given: 'b' };
  assert.deepEqual(markChoices(['nghĩa «a»', 'b'], fb).marks, ['right', 'wrong']);
});

test('dòng đáp án dự phòng đổi «» thành ngoặc kép thường lúc hiển thị', () => {
  const { missing } = markChoices(['a', 'b'], { correct: false, expectedList: ['«x»'], given: 'a' });
  assert.equal(missing, '“x”');
});
