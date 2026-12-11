// Tuỳ chọn hiển thị lớp khoa học dùng chung cho mọi ScienceIndicator: đổi một chỗ thì mọi nơi cập nhật ngay.
// Phần thuần (đọc, ghi, kiểm giá trị) nằm ở science.js để kiểm thử bằng node --test.
import { readDisplay, writeDisplay } from './science.js';

const storage = typeof localStorage !== 'undefined' ? localStorage : null;
let mode = $state(readDisplay(storage));

export const scienceDisplay = {
  get mode() {
    return mode;
  },
  set(next) {
    mode = writeDisplay(storage, next);
  },
};
