-- 0011: Lingora Coach (module `coach`, chiến lược của `planner`).
-- Coach chỉ ghi các bảng dưới đây; không sửa dữ liệu học, không tính lịch ôn. Mọi nhận định lưu kèm
-- căn cứ (`evidence`: JSON [{"label","value"}] do code lấy từ số liệu đã tính, không phải chữ của AI).
-- Thời điểm lưu theo quy ước chung (UTC, RFC 3339 có mili giây); ngày (`*_on`, `week_start`) là ngày
-- địa phương YYYY-MM-DD.

-- Nhận định ngắn sau buổi học, tuần hoặc khi đổi mục tiêu. `seen_at` NULL: sếp chưa xem.
CREATE TABLE coach_insight (
    id         INTEGER PRIMARY KEY,
    kind       TEXT    NOT NULL CHECK (kind IN ('strength', 'weakness', 'habit', 'method', 'progress')),
    text       TEXT    NOT NULL,
    evidence   TEXT    NOT NULL,
    event      TEXT    NOT NULL CHECK (event IN ('session', 'weekly', 'milestone', 'goal')),
    job_id     INTEGER,                       -- việc AI sinh ra nhận định (ai_job.id)
    seen_at    TEXT,
    created_at TEXT    NOT NULL
);
CREATE INDEX coach_insight_created ON coach_insight (created_at);

-- Thẻ «Hôm nay» của Coach: dòng mới nhất là bản đang dùng; chưa có thì giao diện nhận bản do code viết.
CREATE TABLE coach_brief (
    id           INTEGER PRIMARY KEY,
    title        TEXT    NOT NULL,
    message      TEXT    NOT NULL,
    evidence     TEXT    NOT NULL,
    action       TEXT,                        -- JSON {"label","href","minutes"}
    job_id       INTEGER,
    generated_at TEXT    NOT NULL
);

-- Tổng kết tuần (mỗi tuần một dòng). `metrics`, số liệu trước/sau và `verdict` do code tính; AI chỉ
-- viết `headline`, `wins`, `focus`, `strategy` và chữ giải thích của `review_of_previous`.
CREATE TABLE coach_report (
    id                 INTEGER PRIMARY KEY,
    week_start         TEXT    NOT NULL UNIQUE,   -- thứ Hai của tuần được tổng kết
    headline           TEXT    NOT NULL,
    metrics            TEXT    NOT NULL,
    wins               TEXT    NOT NULL,
    focus              TEXT    NOT NULL,
    strategy           TEXT    NOT NULL,
    review_of_previous TEXT,                      -- JSON hoặc NULL
    evidence           TEXT    NOT NULL,
    job_id             INTEGER,
    generated_at       TEXT    NOT NULL
);

-- Đề xuất chiến lược: chờ sếp duyệt. `level` là mức quyền (xem docs/architecture.md); hiện mọi đề xuất
-- là 'approval'. Duyệt thì `starts_on` và `ends_on` (ngày kết thúc, không tính) được đặt; hết hạn thì
-- 'expired'; đã đánh giá lại thì 'evaluated'.
CREATE TABLE coach_proposal (
    id            INTEGER PRIMARY KEY,
    kind          TEXT    NOT NULL CHECK (kind IN ('mix', 'method')),
    level         TEXT    NOT NULL DEFAULT 'approval' CHECK (level IN ('auto', 'bounded', 'approval')),
    title         TEXT    NOT NULL,
    rationale     TEXT    NOT NULL,
    evidence      TEXT    NOT NULL,
    change        TEXT    NOT NULL,               -- JSON như API
    duration_days INTEGER NOT NULL CHECK (duration_days BETWEEN 7 AND 14),
    status        TEXT    NOT NULL DEFAULT 'pending'
                  CHECK (status IN ('pending', 'accepted', 'rejected', 'expired', 'evaluated')),
    week_start    TEXT,                           -- tuần của báo cáo đã sinh ra đề xuất
    job_id        INTEGER,
    created_at    TEXT    NOT NULL,
    decided_at    TEXT,
    starts_on     TEXT,
    ends_on       TEXT,
    evaluation    TEXT                            -- JSON {"verdict","text", số liệu trước/sau}
);
CREATE INDEX coach_proposal_status ON coach_proposal (status);

-- Hồ sơ Coach nhớ về người học: chỉ thêm, dòng mới nhất là bản hiện hành.
CREATE TABLE coach_memory (
    id         INTEGER PRIMARY KEY,
    goal_id    INTEGER,
    profile    TEXT    NOT NULL,                  -- JSON: strengths, weaknesses, habits, current_strategy
    job_id     INTEGER,
    created_at TEXT    NOT NULL
);

-- planner: tỉ lệ từ : mẫu : chữ Hán đang có hiệu lực do sếp duyệt đề xuất của Coach.
-- Hiệu lực từ `starts_on` tới trước `ends_on`; `ended_on` đặt khi bị đề xuất khác thay.
CREATE TABLE coach_strategy (
    id          INTEGER PRIMARY KEY,
    proposal_id INTEGER NOT NULL,
    words       INTEGER NOT NULL CHECK (words BETWEEN 0 AND 100),
    grammar     INTEGER NOT NULL CHECK (grammar BETWEEN 0 AND 100),
    kanji       INTEGER NOT NULL CHECK (kanji BETWEEN 0 AND 100),
    starts_on   TEXT    NOT NULL,
    ends_on     TEXT    NOT NULL,
    ended_on    TEXT,
    created_at  TEXT    NOT NULL,
    CHECK (words + grammar + kanji = 100)
);
