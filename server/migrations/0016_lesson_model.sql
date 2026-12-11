-- Bài giảng ngữ pháp soạn bằng Sol medium (sếp chọn ngày 11/12/2026 sau benchmark Luna low, Luna
-- medium, Sol medium: Sol đúng hơn ở chỗ dễ sai như bảng chia thể). Tạm dùng `gpt-6-sol` vì lúc đó
-- codex-server trả 502 cho `gpt-6.2-sol`; đổi sang 6.2 thì sửa trong màn cài đặt AI, không cần
-- migration. Sếp đã có mức riêng cho loại việc này thì giữ nguyên.
INSERT OR IGNORE INTO ai_setting (kind, model, reasoning, updated_at) VALUES
    ('grammar_lesson', 'gpt-6-sol', 'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));
