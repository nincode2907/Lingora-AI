-- 0012: thang gợi ý và luyện đan xen cặp dễ nhầm (module `memory`, `planner`).
-- Chỉ thêm cột (không UPDATE), nên trigger chặn sửa của review_log không bị đụng. Dòng cũ có giá trị
-- mặc định: không dùng gợi ý, không xem đáp án.

-- Số gợi ý sếp đã mở trước khi trả lời (0–2) và việc «Xem đáp án» (tính là «Quên»).
ALTER TABLE review_log ADD COLUMN hints_used INTEGER NOT NULL DEFAULT 0;
ALTER TABLE review_log ADD COLUMN gave_up    INTEGER NOT NULL DEFAULT 0;

-- Dùng chung bảng hẹn kiểm tra lại cho bước đối chiếu: `analysis` là lần hẹn do AI phân tích lỗi nhầm
-- hai mẫu (như trước), `drill` là bước đối chiếu do code xếp ngay khi sai một mẫu có mẫu dễ nhầm.
ALTER TABLE recheck ADD COLUMN source TEXT NOT NULL DEFAULT 'analysis';
