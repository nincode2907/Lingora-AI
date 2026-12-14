-- 0026: Self-correcting Learning System và Living Roadmap (nhanxet 14/12/2026 vòng sau).
-- Chỉ thêm bảng và view; `review_log` giữ nguyên (trigger chặn sửa và xoá không bị đụng).

-- memory: lượt trả lời không hợp lệ (bài sai đề). Dòng nhật ký gốc giữ để truy vết; mọi phép tính
-- (lịch ôn, lỗ hổng, Evidence Engine, thống kê nhớ) đọc qua `review_log_valid`. Thời gian đã học vẫn
-- là thời gian thật nên các phép đếm thời gian và hoạt động vẫn đọc `review_log`.
CREATE TABLE review_void (
    log_id      INTEGER PRIMARY KEY REFERENCES review_log (id),
    exercise_id INTEGER REFERENCES exercise (id),
    reason      TEXT    NOT NULL,
    created_at  TEXT    NOT NULL
);

CREATE VIEW review_log_valid AS
SELECT * FROM review_log l WHERE NOT EXISTS (SELECT 1 FROM review_void v WHERE v.log_id = l.id);

-- content: vấn đề của một bài tập. source: learner (sếp bấm «Bài này có vấn đề?»), gate (cổng kiểm
-- chất lượng bằng code rà lại bài đã lưu). status: confirmed (đã gỡ bài), dismissed (bài hợp lệ).
-- Bản cá nhân: báo của sếp được xác nhận ngay. Lưu lại để làm ca kiểm thử hồi quy cho cổng kiểm.
CREATE TABLE exercise_issue (
    id          INTEGER PRIMARY KEY,
    exercise_id INTEGER NOT NULL REFERENCES exercise (id),
    log_id      INTEGER REFERENCES review_log (id),
    source      TEXT    NOT NULL CHECK (source IN ('learner', 'gate')),
    reason      TEXT    NOT NULL,
    status      TEXT    NOT NULL DEFAULT 'confirmed' CHECK (status IN ('confirmed', 'dismissed')),
    created_at  TEXT    NOT NULL
);
CREATE INDEX exercise_issue_exercise ON exercise_issue (exercise_id);

-- planner: ảnh chụp dự báo ngày đạt mục tiêu. Mỗi ngày một dòng `daily` (ghi đè trong ngày, giữ trạng
-- thái cuối ngày) và thêm dòng `change` khi giả định đổi (mục tiêu, số phút, số ngày học mỗi tuần,
-- phiên bản thuật toán). Chỉ so hai ảnh chụp cùng giả định.
CREATE TABLE forecast_snapshot (
    id                   INTEGER PRIMARY KEY,
    snapshot_date        TEXT    NOT NULL,
    kind                 TEXT    NOT NULL CHECK (kind IN ('daily', 'change')),
    forecast_version     INTEGER NOT NULL,
    goal_id              INTEGER NOT NULL,
    daily_minutes        INTEGER NOT NULL,
    study_days_per_week  INTEGER NOT NULL,
    remaining_items      INTEGER NOT NULL,
    review_backlog       INTEGER NOT NULL,
    estimated_completion TEXT,
    confidence_level     TEXT    NOT NULL,
    input_hash           TEXT    NOT NULL,
    new_items_today      INTEGER NOT NULL DEFAULT 0,
    beyond_plan_today    INTEGER NOT NULL DEFAULT 0,
    recall_percent       INTEGER NOT NULL DEFAULT 0,
    ms_per_card          INTEGER NOT NULL DEFAULT 0,
    created_at           TEXT    NOT NULL,
    updated_at           TEXT    NOT NULL
);
CREATE UNIQUE INDEX forecast_snapshot_daily ON forecast_snapshot (snapshot_date) WHERE kind = 'daily';
CREATE INDEX forecast_snapshot_date ON forecast_snapshot (snapshot_date);
