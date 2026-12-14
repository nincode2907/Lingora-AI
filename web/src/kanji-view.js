/**
 * Chữ hiển thị của trang chữ Hán (không gọi API).
 */

/** Số chữ được xếp hạng tần suất trong KANJIDIC2. */
export const FREQ_RANKED = 2500;

/**
 * Nghĩa một từ ở danh sách «Học một chữ, hiểu nhiều từ»: nghĩa tiếng Việt (AI soạn hay sếp sửa), rồi
 * nghĩa ngắn của việc dịch nhanh `word_gloss`, cuối cùng là nghĩa tiếng Anh tạm của JMdict (`english`
 * để giao diện ghi «chưa dịch»).
 */
export function wordMeaning(w) {
  const vi = w?.meanings_vi?.value?.find((m) => m && m.trim());
  if (vi) return { text: vi, english: false };
  const gloss = w?.gloss_vi?.value?.trim();
  if (gloss) return { text: gloss, english: false };
  const en = (w?.meanings ?? []).find((m) => m && m.trim()) ?? '';
  return { text: en, english: en !== '' };
}

/** Dòng tần suất: hạng của chữ trong các chữ hay gặp nhất trên báo (trường `freq` của KANJIDIC2). */
export function freqText(freq) {
  if (!Number.isInteger(freq) || freq < 1) return null;
  return {
    value: `hạng ${freq.toLocaleString('vi-VN')} / ${FREQ_RANKED.toLocaleString('vi-VN')}`,
    note: `Thứ hạng trong ${FREQ_RANKED.toLocaleString('vi-VN')} chữ Hán hay gặp nhất trên báo Nhật (KANJIDIC2); hạng 1 là gặp nhiều nhất.`,
  };
}
