-- 0001: khung dữ liệu Mốc 1.
-- Mỗi nhóm bảng thuộc một module; module khác không đọc thẳng bảng này mà gọi hàm công khai.
-- Thời điểm lưu bằng UTC, dạng RFC 3339 có mili giây (2026-12-01T02:00:00.000Z) để so sánh chuỗi được.

-- content: đơn vị kiến thức, trường kèm nguồn, bảng liên kết chung ---------------------------

CREATE TABLE knowledge_item (
    id         INTEGER PRIMARY KEY,
    lang       TEXT    NOT NULL,                 -- mã ngôn ngữ của mục (ja, ...)
    kind       TEXT    NOT NULL CHECK (kind IN ('word', 'kanji', 'component', 'grammar')),
    key        TEXT    NOT NULL,                 -- từ: "chữ viết|cách đọc"; kanji, thành phần: chính chữ đó
    jlpt_level INTEGER CHECK (jlpt_level BETWEEN 1 AND 5),
    is_common  INTEGER NOT NULL DEFAULT 0,       -- từ: cờ thông dụng của JMdict; kanji: chữ jōyō
    sort_rank  INTEGER,                          -- số nhỏ xếp trước (kanji: hạng tần suất KANJIDIC2)
    source_ref TEXT,                             -- ví dụ jmdict:1206900
    created_at TEXT    NOT NULL,
    updated_at TEXT    NOT NULL,
    UNIQUE (lang, kind, key)
);
CREATE INDEX knowledge_item_level ON knowledge_item (lang, kind, jlpt_level, is_common);

-- Giá trị từng trường kèm nguồn. Bản sửa tay (origin = 'manual') luôn thắng: nạp lại dữ liệu gốc
-- chỉ cập nhật dòng có origin = 'source'.
CREATE TABLE item_field (
    item_id    INTEGER NOT NULL REFERENCES knowledge_item (id),
    field      TEXT    NOT NULL,
    value      TEXT    NOT NULL,                 -- chữ thường, hoặc mảng JSON cho trường nhiều giá trị
    origin     TEXT    NOT NULL CHECK (origin IN ('source', 'ai', 'manual')),
    source     TEXT,                             -- jmdict, kanjidic2, kradfile, unihan, ...
    updated_at TEXT    NOT NULL,
    PRIMARY KEY (item_id, field)
);

-- Bảng liên kết chung: (từ mục, tới mục, loại). Mốc 1 dùng 'kanji_in_word' (từ → kanji)
-- và 'component' (kanji → thành phần).
CREATE TABLE link (
    from_id    INTEGER NOT NULL REFERENCES knowledge_item (id),
    to_id      INTEGER NOT NULL REFERENCES knowledge_item (id),
    kind       TEXT    NOT NULL,
    position   INTEGER,
    origin     TEXT    NOT NULL DEFAULT 'source' CHECK (origin IN ('source', 'ai', 'manual')),
    created_at TEXT    NOT NULL,
    PRIMARY KEY (from_id, to_id, kind)
);
CREATE INDEX link_to ON link (to_id, kind);

-- Thông tin lần nạp: phiên bản nguồn, số liệu khớp, độ phủ.
CREATE TABLE content_meta (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- profile: trạng thái từng mục của người học ----------------------------------------------------

CREATE TABLE item_state (
    item_id    INTEGER PRIMARY KEY REFERENCES knowledge_item (id),
    state      TEXT NOT NULL CHECK (state IN ('learning', 'mastered', 'known_before', 'dropped')),
    updated_at TEXT NOT NULL
);

-- memory: thẻ ôn theo kỹ năng (lịch FSRS riêng) và nhật ký lượt trả lời ---------------------------

CREATE TABLE review_card (
    id             INTEGER PRIMARY KEY,
    item_id        INTEGER NOT NULL REFERENCES knowledge_item (id),
    skill          TEXT    NOT NULL,             -- meaning, reading (recall để Mốc 2)
    due            TEXT    NOT NULL,
    stability      REAL    NOT NULL DEFAULT 0,
    difficulty     REAL    NOT NULL DEFAULT 0,
    elapsed_days   INTEGER NOT NULL DEFAULT 0,
    scheduled_days INTEGER NOT NULL DEFAULT 0,
    reps           INTEGER NOT NULL DEFAULT 0,
    lapses         INTEGER NOT NULL DEFAULT 0,
    state          TEXT    NOT NULL DEFAULT 'new' CHECK (state IN ('new', 'learning', 'review', 'relearning')),
    last_review    TEXT,
    created_at     TEXT    NOT NULL,
    UNIQUE (item_id, skill)
);
CREATE INDEX review_card_due ON review_card (due);

-- Chỉ thêm: trigger bên dưới chặn UPDATE và DELETE.
CREATE TABLE review_log (
    id                   INTEGER PRIMARY KEY,
    card_id              INTEGER NOT NULL REFERENCES review_card (id),
    rating               INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 4),  -- 1 Quên, 2 Khó, 3 Được, 4 Dễ
    exercise_type        TEXT    NOT NULL,                                 -- dạng bài: flip, ...
    shown_at             TEXT    NOT NULL,
    answered_at          TEXT    NOT NULL,
    response_ms          INTEGER NOT NULL CHECK (response_ms >= 0),
    state_before         TEXT    NOT NULL,
    due_before           TEXT    NOT NULL,
    due_after            TEXT    NOT NULL,
    stability_after      REAL    NOT NULL,
    difficulty_after     REAL    NOT NULL,
    scheduled_days_after INTEGER NOT NULL
);
CREATE INDEX review_log_card ON review_log (card_id);
CREATE INDEX review_log_answered ON review_log (answered_at);

CREATE TRIGGER review_log_no_update BEFORE UPDATE ON review_log
BEGIN
    SELECT RAISE(ABORT, 'review_log chỉ cho thêm, không sửa');
END;

CREATE TRIGGER review_log_no_delete BEFORE DELETE ON review_log
BEGIN
    SELECT RAISE(ABORT, 'review_log chỉ cho thêm, không xoá');
END;

-- planner: các lần chọn mục mới kèm lý do ----------------------------------------------------------

CREATE TABLE plan_pick (
    id        INTEGER PRIMARY KEY,
    item_id   INTEGER NOT NULL REFERENCES knowledge_item (id),
    reason    TEXT    NOT NULL,
    picked_at TEXT    NOT NULL,
    local_day TEXT    NOT NULL                   -- YYYY-MM-DD theo giờ địa phương (TZ)
);
CREATE INDEX plan_pick_day ON plan_pick (local_day);
