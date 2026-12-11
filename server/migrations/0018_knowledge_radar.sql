-- Knowledge Radar MVP (Coach vòng sau Đợt 5, nhanxet mục 3.2, 3.4, 5; radaridea.md).
--
-- Câu dò có hai mục đích: `verify` (như cũ: dò lại mục «đã biết», sai thì về lịch học) và `explore`
-- (thăm dò mục chưa học: sai không tính là lỗi, đúng là bằng chứng năng lực).
ALTER TABLE probe ADD COLUMN purpose TEXT NOT NULL DEFAULT 'verify'
    CHECK (purpose IN ('verify', 'explore'));

-- Sếp kể đã học một mục ở ngoài app (qua Chat với Coach). Chỉ là lời kể: mục được ưu tiên thăm dò,
-- không bao giờ tự thành «đã biết» chỉ nhờ lời kể.
CREATE TABLE radar_claim (
    id          INTEGER PRIMARY KEY,
    item_id     INTEGER NOT NULL REFERENCES knowledge_item (id),
    note        TEXT    NOT NULL,
    source      TEXT    NOT NULL CHECK (source IN ('chat')),
    status      TEXT    NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'verified', 'not_yet')),
    created_at  TEXT    NOT NULL,
    resolved_at TEXT
);
CREATE INDEX radar_claim_item ON radar_claim (item_id);

-- Mục Radar tự xác nhận đã biết (đúng ở nhiều lần cách nhau thật, xem planner::radar), kèm căn cứ và
-- ngày dự kiến đạt mục tiêu ngay trước và ngay sau khi xác nhận (simulator lộ trình tính trong cùng
-- giao dịch, nên chênh lệch là của riêng lần xác nhận này). Sai mới ở mục đã xác nhận thì mục về lịch
-- học và `reopened_at` được ghi.
CREATE TABLE radar_confirm (
    item_id      INTEGER PRIMARY KEY REFERENCES knowledge_item (id),
    evidence     TEXT    NOT NULL,                                  -- JSON: các lượt làm căn cứ
    eta_before   TEXT,
    eta_after    TEXT,
    confirmed_at TEXT    NOT NULL,
    notified_at  TEXT,                                              -- sếp đã xem thông báo của Coach
    reopened_at  TEXT                                               -- sai mới: mục về lịch học
);

-- Lần sếp mở học một bài giảng («Bắt đầu học»): phương pháp của bài giảng tính là đã áp dụng theo
-- hoạt động thật, không theo việc có thẻ ôn (nhanxet 3.4).
CREATE TABLE lesson_open (
    id        INTEGER PRIMARY KEY,
    item_id   INTEGER NOT NULL REFERENCES knowledge_item (id),
    opened_at TEXT    NOT NULL
);
CREATE INDEX lesson_open_item ON lesson_open (item_id);

-- Lần sếp đóng thông báo «phát hiện tiến bộ» của Coach (để không nhắc lại cùng một tín hiệu).
CREATE TABLE radar_notice (
    id           INTEGER PRIMARY KEY,
    dismissed_at TEXT    NOT NULL
);
