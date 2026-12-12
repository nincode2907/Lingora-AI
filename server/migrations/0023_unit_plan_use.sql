-- C3 · Kết nối kiến thức (nhanxet ngày 12/12/2026 vòng sau, mục 9): kế hoạch dạy không đổi giữa buổi.
-- Lần đầu một ngày học dùng kế hoạch của Unit (giới thiệu mục mới, mục tiêu hôm nay) thì chốt phiên bản
-- đang dùng cho cả ngày đó. AI soạn xong bản mới giữa ngày cũng không đổi bài đang học; ngày sau mới
-- dùng bản mới. Bản sếp tự sửa tay thì dùng ngay (sếp chủ động đổi).
CREATE TABLE unit_plan_use (
    local_day TEXT    NOT NULL,              -- YYYY-MM-DD theo giờ địa phương
    unit_key  TEXT    NOT NULL,
    plan_id   INTEGER NOT NULL REFERENCES unit_plan (id),
    locked_at TEXT    NOT NULL,
    PRIMARY KEY (local_day, unit_key)
);

-- Bằng chứng theo đúng phiên bản: lượt trả lời về một mục của Unit ghi kèm phiên bản kế hoạch đã chốt
-- của ngày đó. Bảng riêng (không thêm cột vào `review_log` của `memory`).
CREATE TABLE unit_plan_evidence (
    log_id  INTEGER PRIMARY KEY REFERENCES review_log (id),
    plan_id INTEGER NOT NULL REFERENCES unit_plan (id),
    item_id INTEGER NOT NULL REFERENCES knowledge_item (id)
);
CREATE INDEX unit_plan_evidence_plan ON unit_plan_evidence (plan_id);
