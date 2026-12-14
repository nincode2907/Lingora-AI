-- FSRS Rating Policy (nhanxet 14/12/2026, mục 3): gợi ý lộ một phần đáp án (âm đầu, chữ đầu, mảnh đầu
-- câu, cặp ghép sẵn) thì câu đúng không được tính là tự nhớ (chấm «Quên»). Ghi lại để «tính là đúng»
-- không nâng lượt đó lên «Khó». Chỉ thêm cột, trigger chặn sửa của `review_log` không bị đụng.
ALTER TABLE review_log ADD COLUMN hint_revealed INTEGER NOT NULL DEFAULT 0;

-- Bản sửa «em đoán thôi» (câu máy chấm đúng nhưng sếp tự nhận là đoán) dùng chung `review_override`,
-- `new_rating` = 1. Cột `kind` phân biệt hai loại sửa.
ALTER TABLE review_override ADD COLUMN kind TEXT NOT NULL DEFAULT 'count_correct';
