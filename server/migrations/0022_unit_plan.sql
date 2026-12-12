-- Unit Teaching Plan (sếp chốt ngày 12/12/2026): kế hoạch dạy của một Unit, đã kiểm, dùng chung cho
-- bài giảng, luyện có hướng dẫn và bài đọc của Unit. Mỗi lần AI soạn lại hay sếp sửa tay thêm một
-- phiên bản; bản cũ chuyển `superseded`, không xoá (đổi mục tiêu cũng giữ lịch sử).
-- `unit_key` gồm mã mục tiêu và mã tập mục của Unit, nên Unit của mục tiêu cũ không bị dùng nhầm.
-- `edited_fields`: các trường sếp đã sửa tay (mảng JSON); AI soạn lại thì giữ nguyên các trường này.
CREATE TABLE unit_plan (
    id             INTEGER PRIMARY KEY,
    unit_key       TEXT    NOT NULL,
    goal_id        INTEGER NOT NULL,
    version        INTEGER NOT NULL,
    schema_version INTEGER NOT NULL,
    status         TEXT    NOT NULL CHECK (status IN ('active', 'superseded')),
    origin         TEXT    NOT NULL CHECK (origin IN ('ai', 'manual', 'mixed')),
    job_id         INTEGER REFERENCES ai_job (id),
    model          TEXT,
    plan           TEXT    NOT NULL,
    edited_fields  TEXT    NOT NULL DEFAULT '[]',
    created_at     TEXT    NOT NULL,
    UNIQUE (unit_key, version)
);
CREATE UNIQUE INDEX unit_plan_one_active ON unit_plan (unit_key) WHERE status = 'active';
CREATE INDEX unit_plan_goal ON unit_plan (goal_id, status);

-- Kế hoạch dạy soạn bằng Sol medium ở giai đoạn đầu (sếp chọn ngày 12/12/2026; benchmark Luna medium
-- sau khi có tập mẫu). Sếp đã có mức riêng cho loại việc này thì giữ nguyên.
INSERT OR IGNORE INTO ai_setting (kind, model, reasoning, updated_at) VALUES
    ('unit_plan', 'gpt-6-sol', 'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));
