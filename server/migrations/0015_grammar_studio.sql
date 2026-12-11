-- lingora:foreign_keys_off
-- 0015: Grammar Studio (Coach đợt 5).
-- 1. Loại liên kết: liên kết «cần biết trước» do AI đề xuất chuyển sang `recommended_before` (nên học
--    trước, không chặn lộ trình); chỉ `prerequisite` sếp thêm hoặc xác nhận mới chặn. Liên kết «dễ nhầm»
--    AI nối từ lỗi sai thật được ghi thêm `personal_confusion` (sếp thật sự từng nhầm).
-- 2. Bảng `exercise` dựng lại để nhận ba dạng bài mới: correction (sửa câu sai), conjugation (chia
--    thể), situation (chọn tình huống). Giữ nguyên id và mọi dòng cũ.
-- 3. Bảng `practice_attempt`: lượt làm thử ở trang mẫu («Học ngay»), không vào lịch FSRS.

-- 1. Liên kết ------------------------------------------------------------------------------------
INSERT OR IGNORE INTO link (from_id, to_id, kind, position, origin, created_at)
SELECT from_id, to_id, 'recommended_before', position, origin, created_at
FROM link WHERE kind = 'prerequisite' AND origin = 'ai';
DELETE FROM link WHERE kind = 'prerequisite' AND origin = 'ai';

-- Liên kết AI đề xuất sếp đã gỡ: nhớ ở loại mới để AI không đề xuất lại.
INSERT OR IGNORE INTO link_dismissed (from_id, to_id, kind, created_at)
SELECT d.from_id, d.to_id, 'recommended_before', d.created_at
FROM link_dismissed d WHERE d.kind = 'prerequisite';

INSERT OR IGNORE INTO link (from_id, to_id, kind, position, origin, created_at)
SELECT from_id, to_id, 'personal_confusion', NULL, 'ai', created_at
FROM link WHERE kind = 'confusable' AND origin = 'ai';

-- 2. Bài tập: thêm dạng mới -----------------------------------------------------------------------
CREATE TABLE exercise_new (
    id             INTEGER PRIMARY KEY,
    item_id        INTEGER NOT NULL REFERENCES knowledge_item (id),
    kind           TEXT    NOT NULL CHECK (kind IN ('choice', 'cloze', 'matching', 'ordering',
                                                    'correction', 'conjugation', 'situation')),
    purpose        TEXT    NOT NULL DEFAULT 'practice' CHECK (purpose IN ('practice', 'contrast')),
    payload        TEXT    NOT NULL,
    origin         TEXT    NOT NULL CHECK (origin IN ('ai', 'manual')),
    schema_version INTEGER NOT NULL,
    contrast_with  INTEGER REFERENCES knowledge_item (id),
    created_at     TEXT    NOT NULL,
    retired_at     TEXT,
    document_id    INTEGER REFERENCES knowledge_item (id)
);
INSERT INTO exercise_new (id, item_id, kind, purpose, payload, origin, schema_version, contrast_with,
                          created_at, retired_at, document_id)
SELECT id, item_id, kind, purpose, payload, origin, schema_version, contrast_with,
       created_at, retired_at, document_id
FROM exercise;
DROP TABLE exercise;
ALTER TABLE exercise_new RENAME TO exercise;
CREATE INDEX exercise_item ON exercise (item_id, purpose);

-- 3. Lượt làm thử ở trang mẫu (module assessment). Không có thẻ, không đổi lịch ôn.
CREATE TABLE practice_attempt (
    id          INTEGER PRIMARY KEY,
    item_id     INTEGER NOT NULL REFERENCES knowledge_item (id),
    exercise_id INTEGER NOT NULL REFERENCES exercise (id),
    correct     INTEGER NOT NULL CHECK (correct IN (0, 1)),
    given       TEXT    NOT NULL,
    response_ms INTEGER NOT NULL,
    created_at  TEXT    NOT NULL
);
CREATE INDEX practice_attempt_item ON practice_attempt (item_id, created_at);
