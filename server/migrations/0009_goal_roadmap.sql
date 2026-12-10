-- 0009: Mốc 5 — mục tiêu, bài dò đầu vào, lộ trình, câu dò, động lực.
-- Chỉ thêm bảng và cột; không dựng lại bảng cũ (`plan_pick.kind` không có ràng buộc CHECK).

-- profile: các phiên bản mục tiêu (chỉ thêm: đổi mục tiêu là thêm một dòng kèm lý do) ------------
CREATE TABLE learner_goal (
    id              INTEGER PRIMARY KEY,
    goal_kind       TEXT    NOT NULL CHECK (goal_kind IN ('jlpt', 'documents', 'general')),
    target_level    INTEGER CHECK (target_level BETWEEN 1 AND 5),   -- thi JLPT: bắt buộc
    self_level      INTEGER CHECK (self_level BETWEEN 1 AND 5),     -- tự đánh giá; NULL: mới bắt đầu
    exam_date       TEXT,                                           -- YYYY-MM-DD
    minutes_per_day INTEGER NOT NULL CHECK (minutes_per_day BETWEEN 5 AND 240),
    skipped_skills  TEXT    NOT NULL DEFAULT '[]',                  -- JSON: mã kỹ năng tạm bỏ
    reason          TEXT    NOT NULL,
    created_at      TEXT    NOT NULL,
    CHECK (goal_kind != 'jlpt' OR target_level IS NOT NULL)
);

CREATE TRIGGER learner_goal_no_update BEFORE UPDATE ON learner_goal
BEGIN
    SELECT RAISE(ABORT, 'learner_goal chỉ cho thêm, không sửa');
END;

CREATE TRIGGER learner_goal_no_delete BEFORE DELETE ON learner_goal
BEGIN
    SELECT RAISE(ABORT, 'learner_goal chỉ cho thêm, không xoá');
END;

-- assessment: bài dò đầu vào ----------------------------------------------------------------------
-- `questions` giữ cả đáp án (không gửi giao diện). Lượt trả lời chỉ thêm.
CREATE TABLE placement_test (
    id          INTEGER PRIMARY KEY,
    goal_id     INTEGER REFERENCES learner_goal (id),
    self_level  INTEGER CHECK (self_level BETWEEN 1 AND 5),
    questions   TEXT    NOT NULL,
    note        TEXT,                                               -- vì sao ít câu hơn dự kiến
    created_at  TEXT    NOT NULL,
    finished_at TEXT
);

CREATE TABLE placement_answer (
    id          INTEGER PRIMARY KEY,
    test_id     INTEGER NOT NULL REFERENCES placement_test (id),
    position    INTEGER NOT NULL,
    item_id     INTEGER NOT NULL REFERENCES knowledge_item (id),
    choice      TEXT,                                               -- NULL: «Không biết»
    correct     INTEGER NOT NULL CHECK (correct IN (0, 1)),
    response_ms INTEGER NOT NULL CHECK (response_ms >= 0),
    answered_at TEXT    NOT NULL,
    UNIQUE (test_id, position)
);
CREATE INDEX placement_answer_item ON placement_answer (item_id);
CREATE INDEX placement_answer_answered ON placement_answer (answered_at);

CREATE TRIGGER placement_answer_no_update BEFORE UPDATE ON placement_answer
BEGIN
    SELECT RAISE(ABORT, 'placement_answer chỉ cho thêm, không sửa');
END;

CREATE TRIGGER placement_answer_no_delete BEFORE DELETE ON placement_answer
BEGIN
    SELECT RAISE(ABORT, 'placement_answer chỉ cho thêm, không xoá');
END;

CREATE TRIGGER placement_test_no_delete BEFORE DELETE ON placement_test
BEGIN
    SELECT RAISE(ABORT, 'placement_test không xoá');
END;

-- planner ----------------------------------------------------------------------------------------
-- Thành phần điểm của lần chọn (JSON), để ghép mục «vì sao hôm nay học những bài này».
ALTER TABLE plan_pick ADD COLUMN score_detail TEXT;

-- «Học thêm»: mỗi lần bấm thêm một lô thẻ mới cho ngày đó. Chỉ ghi số mục thật sự chọn được, chia
-- theo loại (từ, mẫu, chữ Hán) đã nhận suất; bấm mà không chọn được mục nào thì không ghi dòng nào.
CREATE TABLE plan_extra (
    id         INTEGER PRIMARY KEY,
    local_day  TEXT    NOT NULL,
    amount     INTEGER NOT NULL CHECK (amount > 0),
    words      INTEGER NOT NULL DEFAULT 0 CHECK (words >= 0),
    grammar    INTEGER NOT NULL DEFAULT 0 CHECK (grammar >= 0),
    kanji      INTEGER NOT NULL DEFAULT 0 CHECK (kanji >= 0),
    created_at TEXT    NOT NULL,
    CHECK (amount = words + grammar + kanji)
);
CREATE INDEX plan_extra_day ON plan_extra (local_day);

-- Số thẻ mới của từng ngày theo mục tiêu: tính một lần đầu ngày (và tính lại khi đổi mục tiêu hoặc
-- thời gian học) để con số không nhảy trong ngày khi sếp ôn bớt thẻ.
CREATE TABLE plan_day (
    local_day  TEXT    PRIMARY KEY,
    goal_id    INTEGER NOT NULL REFERENCES learner_goal (id),
    quota      TEXT    NOT NULL,                                   -- JSON
    created_at TEXT    NOT NULL
);

-- Bản lộ trình: ảnh chụp lúc lập hoặc lập lại (đổi mục tiêu, thời gian, duyệt đề xuất). Chỉ thêm.
CREATE TABLE plan_version (
    id         INTEGER PRIMARY KEY,
    goal_id    INTEGER NOT NULL REFERENCES learner_goal (id),
    reason     TEXT    NOT NULL,
    snapshot   TEXT    NOT NULL,
    created_at TEXT    NOT NULL
);

CREATE TRIGGER plan_version_no_update BEFORE UPDATE ON plan_version
BEGIN
    SELECT RAISE(ABORT, 'plan_version chỉ cho thêm, không sửa');
END;

CREATE TRIGGER plan_version_no_delete BEFORE DELETE ON plan_version
BEGIN
    SELECT RAISE(ABORT, 'plan_version chỉ cho thêm, không xoá');
END;

-- Câu dò cho mục «đã biết»: xếp theo ngày, trả lời một lần.
CREATE TABLE probe (
    id          INTEGER PRIMARY KEY,
    item_id     INTEGER NOT NULL REFERENCES knowledge_item (id),
    local_day   TEXT    NOT NULL,
    question    TEXT    NOT NULL,                                   -- JSON, có đáp án
    created_at  TEXT    NOT NULL,
    answered_at TEXT,
    choice      TEXT,
    correct     INTEGER CHECK (correct IN (0, 1)),
    response_ms INTEGER CHECK (response_ms >= 0),
    session_id  INTEGER REFERENCES study_session (id)
);
CREATE INDEX probe_day ON probe (local_day);
CREATE INDEX probe_item ON probe (item_id);

-- Đề xuất chỉnh lộ trình của lần AI rà hằng tuần: chỉ áp dụng khi sếp duyệt. `goal_id` và
-- `base_minutes` là mục tiêu và số phút lúc xếp việc rà (số liệu AI đã đọc); mục tiêu đổi sau đó thì
-- đề xuất thành «cũ» (`outdated`) khi sếp bấm duyệt, không ghi đè thay đổi của sếp.
CREATE TABLE plan_review (
    id           INTEGER PRIMARY KEY,
    week_start   TEXT    NOT NULL UNIQUE,                           -- thứ Hai của tuần được rà
    goal_id      INTEGER NOT NULL REFERENCES learner_goal (id),
    base_minutes INTEGER NOT NULL,
    proposal     TEXT    NOT NULL,                                  -- JSON đã kiểm
    status       TEXT    NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'approved', 'rejected', 'outdated')),
    created_at  TEXT    NOT NULL,
    decided_at  TEXT
);

-- motivation -------------------------------------------------------------------------------------
-- Thành tựu theo năng lực: chỉ thêm, không bao giờ xoá (kể cả khi lộ trình đổi).
CREATE TABLE achievement (
    id         INTEGER PRIMARY KEY,
    code       TEXT    NOT NULL UNIQUE,
    title      TEXT    NOT NULL,
    detail     TEXT    NOT NULL,
    local_day  TEXT    NOT NULL,
    created_at TEXT    NOT NULL
);

CREATE TRIGGER achievement_no_update BEFORE UPDATE ON achievement
BEGIN
    SELECT RAISE(ABORT, 'achievement chỉ cho thêm, không sửa');
END;

CREATE TRIGGER achievement_no_delete BEFORE DELETE ON achievement
BEGIN
    SELECT RAISE(ABORT, 'achievement chỉ cho thêm, không xoá');
END;

-- Mức cao nhất đã đạt trong từng ngày (giờ địa phương), ghi mỗi khi có lượt trả lời; chỉ nâng lên.
-- studied: «có học» theo luật chuỗi (ôn xong thẻ đến hạn; ngày không có thẻ đến hạn thì xong một
-- khối việc); rhythm: «giữ nhịp» (xong một buổi 5 phút); goal: «đạt mục tiêu»; extra: «học thêm».
CREATE TABLE day_status (
    local_day  TEXT    PRIMARY KEY,
    studied    INTEGER NOT NULL DEFAULT 0 CHECK (studied IN (0, 1)),
    rhythm     INTEGER NOT NULL DEFAULT 0 CHECK (rhythm IN (0, 1)),
    goal       INTEGER NOT NULL DEFAULT 0 CHECK (goal IN (0, 1)),
    extra      INTEGER NOT NULL DEFAULT 0 CHECK (extra IN (0, 1)),
    goal_at    TEXT,                                                -- lúc đạt mục tiêu lần đầu trong ngày
    updated_at TEXT    NOT NULL
);

-- Ngày đã học trước khi có bảng này (kho trước Mốc 5): dựng lại các mức xác định được từ nhật ký cũ,
-- để lịch không tô các ngày đó là «không học».
-- - rhythm: có buổi 5 phút đã kết thúc và có lượt trả lời, theo ngày bắt đầu buổi.
-- - studied: luật chuỗi cũ, xét lúc lượt cuối cùng của ngày (thẻ ôn, bài đọc): không còn thẻ đã học
--   (không tính thẻ mới) của mục chưa «đã biết», chưa «bỏ», còn trong dữ liệu gốc mà đến hạn
--   (`due_after` của lượt gần nhất của thẻ không muộn hơn lúc đó).
-- - goal, extra: chưa có mục tiêu trước Mốc 5 nên để 0.
-- Ngày theo giờ địa phương: `date(..., 'localtime')` dùng biến `TZ` của tiến trình, như `chrono::Local`.
INSERT INTO day_status (local_day, studied, rhythm, goal, extra, goal_at, updated_at)
SELECT d.local_day,
       NOT EXISTS (
           SELECT 1 FROM review_card c
           WHERE (SELECT l.due_after FROM review_log l
                  WHERE l.card_id = c.id AND l.answered_at <= d.t_last
                  ORDER BY l.answered_at DESC, l.id DESC LIMIT 1) <= d.t_last
             AND c.item_id NOT IN (SELECT item_id FROM item_state
                                   WHERE state IN ('known_before', 'dropped'))
             AND c.item_id NOT IN (SELECT id FROM knowledge_item WHERE retired_at IS NOT NULL)
       ),
       EXISTS (
           SELECT 1 FROM study_session s
           WHERE s.local_day = d.local_day AND s.finished_at IS NOT NULL
             AND EXISTS (SELECT 1 FROM review_log l WHERE l.session_id = s.id)
       ),
       0, 0, NULL, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
FROM (
    SELECT local_day, MAX(at) AS t_last
    FROM (
        SELECT date(answered_at, 'localtime') AS local_day, answered_at AS at FROM review_log
        UNION ALL
        SELECT local_day, answered_at FROM reading_attempt
    )
    GROUP BY local_day
) d;
