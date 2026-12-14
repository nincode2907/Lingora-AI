-- Nhận định Coach hết hiệu lực khi một lượt trả lời làm căn cứ bị vô hiệu (bài sai đề, nhanxet
-- 14/12/2026 mục 6): giữ dòng gốc để truy vết, ghi thời điểm và lý do hết hiệu lực.
ALTER TABLE coach_insight ADD COLUMN invalidated_at     TEXT;
ALTER TABLE coach_insight ADD COLUMN invalidated_reason TEXT;
