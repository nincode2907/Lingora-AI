-- C4 · Luyện có hướng dẫn (Unit Teaching Plan, sếp chốt ngày 12/12/2026): sau trang giới thiệu, buổi học
-- chạy các bước `guided` của kế hoạch dạy đã chốt trong ngày. Kết quả ghi riêng ở đây, kèm đúng phiên
-- bản kế hoạch: là thời gian học (cùng ngân sách phút), không phải lượt trả lời của thẻ (không vào
-- `review_log`, không đổi lịch FSRS, không tính là bằng chứng tự nhớ).
CREATE TABLE guided_practice (
    id          INTEGER PRIMARY KEY,
    plan_id     INTEGER NOT NULL REFERENCES unit_plan (id),
    step        INTEGER NOT NULL,              -- vị trí trong `practice` của bản kế hoạch
    item_ids    TEXT    NOT NULL,              -- JSON: mục của bước
    form        TEXT    NOT NULL,              -- dạng ghi trong kế hoạch
    correct     INTEGER NOT NULL,
    response_ms INTEGER NOT NULL,              -- đã chặn như thời gian học của lượt ôn
    given       TEXT    NOT NULL,
    answered_at TEXT    NOT NULL,
    local_day   TEXT    NOT NULL               -- YYYY-MM-DD theo giờ địa phương
);
CREATE INDEX guided_practice_step ON guided_practice (plan_id, step);
CREATE INDEX guided_practice_answered ON guided_practice (answered_at);
