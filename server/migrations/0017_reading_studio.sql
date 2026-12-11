-- Reading Studio (Coach đợt 6).
--
-- Bài đọc khuôn v2 lưu thêm cách tách câu: mỗi câu có bản dịch tiếng Việt và các từ (dạng trong
-- câu, dạng từ điển, cách đọc) để bật furigana và chạm tra từ. Bài khuôn v1 để NULL: giao diện ẩn
-- các tính năng đó, bài vẫn đọc và làm được.
ALTER TABLE reading_passage ADD COLUMN sentences TEXT;
-- Câu dẫn chứng của từng câu hỏi: chỉ số câu trong `reading_passage.sentences`. NULL với bài v1.
ALTER TABLE reading_question ADD COLUMN evidence INTEGER;

-- Quản trị AI: thống kê theo loại việc.
-- `regenerations`: số lần sếp bấm «Soạn lại» (hoặc «Thử lại») một việc đã xong hay đã lỗi.
-- `total_attempts`: tổng số lần gọi AI của việc, không đặt lại khi soạn lại (khác `attempts`).
ALTER TABLE ai_job ADD COLUMN regenerations INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ai_job ADD COLUMN total_attempts INTEGER NOT NULL DEFAULT 0;
UPDATE ai_job SET total_attempts = attempts;
