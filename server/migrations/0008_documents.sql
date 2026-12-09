-- lingora:foreign_keys_off
-- 0008: tài liệu của sếp, bảng tra JMdict và đọc hiểu (Mốc 4).
--
-- 1. Thêm loại mục `document` vào `knowledge_item` để tài liệu nối được với mục qua bảng liên kết
--    chung (loại `source_document`, mục → tài liệu). SQLite không đổi được ràng buộc CHECK tại chỗ,
--    nên dựng lại bảng theo cách 12 bước như migration 0003: mọi cột, id và chỉ mục giữ nguyên nên
--    các bảng khác vẫn trỏ đúng mục. Bộ chạy migration kiểm `PRAGMA foreign_key_check` trước khi commit.
-- 2. Bảng mới: tài liệu và đoạn (content), ứng viên rút từ tài liệu (content), bảng tra JMdict
--    (content, ghi lúc nạp), bài đọc và câu hỏi (content), lượt làm bài đọc (assessment, chỉ thêm).

CREATE TABLE knowledge_item_new (
    id         INTEGER PRIMARY KEY,
    lang       TEXT    NOT NULL,
    kind       TEXT    NOT NULL CHECK (kind IN ('word', 'kanji', 'component', 'grammar', 'sentence',
                                                'topic', 'document')),
    key        TEXT    NOT NULL,                 -- từ: "chữ viết|cách đọc"; kanji, thành phần: chính chữ đó;
                                                 -- câu: chính câu đó; chủ đề: mã chủ đề; tài liệu: doc:<id>
    jlpt_level INTEGER CHECK (jlpt_level BETWEEN 1 AND 5),
    is_common  INTEGER NOT NULL DEFAULT 0,
    sort_rank  INTEGER,
    source_ref TEXT,
    created_at TEXT    NOT NULL,
    updated_at TEXT    NOT NULL,
    retired_at TEXT,
    UNIQUE (lang, kind, key)
);

INSERT INTO knowledge_item_new
    (id, lang, kind, key, jlpt_level, is_common, sort_rank, source_ref, created_at, updated_at, retired_at)
SELECT id, lang, kind, key, jlpt_level, is_common, sort_rank, source_ref, created_at, updated_at, retired_at
FROM knowledge_item;

DROP TABLE knowledge_item;
ALTER TABLE knowledge_item_new RENAME TO knowledge_item;
CREATE INDEX knowledge_item_level ON knowledge_item (lang, kind, jlpt_level, is_common);

-- content: tài liệu sếp nhập ------------------------------------------------------------------
-- Một dòng cho mỗi mục `document`. `body` là chữ đã chuẩn hoá (tối đa 100.000 ký tự); nhập lại đúng
-- chữ đó thì dùng lại tài liệu cũ.
CREATE TABLE document (
    item_id     INTEGER PRIMARY KEY REFERENCES knowledge_item (id),
    title       TEXT    NOT NULL,
    source_kind TEXT    NOT NULL CHECK (source_kind IN ('paste', 'text', 'pdf')),
    file_name   TEXT,
    body        TEXT    NOT NULL,
    char_count  INTEGER NOT NULL,
    created_at  TEXT    NOT NULL
);
CREATE INDEX document_size ON document (char_count);

-- Đoạn app tự cắt (khoảng 1200 ký tự, cắt ở cuối câu). Mỗi đoạn là một việc AI rút từ.
CREATE TABLE document_chunk (
    id          INTEGER PRIMARY KEY,
    document_id INTEGER NOT NULL REFERENCES knowledge_item (id),
    position    INTEGER NOT NULL,
    text        TEXT    NOT NULL,
    UNIQUE (document_id, position)
);

-- Ứng viên AI rút được, đã đối chiếu từ điển (app tự đối chiếu, không phải AI).
-- kind = word: `ai_written`/`ai_reading` là dạng AI đưa; `dict_status`:
--   match (cặp chữ viết – cách đọc có trong JMdict), reading_mismatch (chữ viết có, cách đọc lệch:
--   `dict_*` là dạng đúng của từ điển), not_found (không có trong từ điển, không cho thêm).
-- kind = grammar: listed (mẫu trong danh sách của kho, `grammar_id`), unlisted (AI thấy nhưng không có
--   trong danh sách: chỉ hiện, không cho thêm).
-- `accepted_item_id`: mục trong kho đã nối với tài liệu khi sếp chọn.
CREATE TABLE document_candidate (
    id               INTEGER PRIMARY KEY,
    document_id      INTEGER NOT NULL REFERENCES knowledge_item (id),
    chunk_id         INTEGER NOT NULL REFERENCES document_chunk (id),
    kind             TEXT    NOT NULL CHECK (kind IN ('word', 'grammar')),
    ai_key           TEXT    NOT NULL,               -- word: ai_written|ai_reading; grammar: mẫu
    surface          TEXT    NOT NULL,               -- đúng như trong tài liệu
    ai_written       TEXT,
    ai_reading       TEXT,
    dict_status      TEXT    NOT NULL CHECK (dict_status IN ('match', 'reading_mismatch', 'not_found',
                                                             'listed', 'unlisted')),
    dict_written     TEXT,
    dict_reading     TEXT,
    dict_seq         TEXT,
    grammar_id       INTEGER REFERENCES knowledge_item (id),
    accepted_item_id INTEGER REFERENCES knowledge_item (id),
    created_at       TEXT    NOT NULL,
    UNIQUE (document_id, kind, ai_key)
);

-- Bảng tra JMdict (mọi mục, không chỉ từ JLPT), ghi lại mỗi lần nạp. Từ chỉ có kana: written = reading.
CREATE TABLE dict_form (
    written     TEXT    NOT NULL,
    reading     TEXT    NOT NULL,
    seq         TEXT    NOT NULL,
    common      INTEGER NOT NULL DEFAULT 0,
    meanings_en TEXT    NOT NULL,                     -- mảng JSON, tối đa 3 nghĩa
    PRIMARY KEY (written, reading, seq)
) WITHOUT ROWID;

-- Bài tập soạn từ tài liệu: AI soạn lại bài luyện chung (`grammar_exercises`) không gỡ bài này.
ALTER TABLE exercise ADD COLUMN document_id INTEGER REFERENCES knowledge_item (id);

-- content: bài đọc hiểu -------------------------------------------------------------------------
-- source = learned: AI viết đoạn từ mục đã học (`item_ids`); document: app trích nguyên văn một đoạn
-- của tài liệu, AI chỉ soạn câu hỏi. Đoạn văn không bao giờ thành thẻ ôn.
CREATE TABLE reading_passage (
    id             INTEGER PRIMARY KEY,
    lang           TEXT    NOT NULL,
    source         TEXT    NOT NULL CHECK (source IN ('learned', 'document')),
    document_id    INTEGER REFERENCES knowledge_item (id),
    title          TEXT    NOT NULL,
    body           TEXT    NOT NULL,
    translation_vi TEXT,
    item_ids       TEXT    NOT NULL DEFAULT '[]',
    input_key      TEXT    NOT NULL UNIQUE,         -- khoá của việc AI đã soạn bài này
    schema_version INTEGER NOT NULL,
    created_at     TEXT    NOT NULL
);

-- Câu hỏi chọn đáp án (khuôn `choice` của bài tập).
CREATE TABLE reading_question (
    id         INTEGER PRIMARY KEY,
    passage_id INTEGER NOT NULL REFERENCES reading_passage (id),
    position   INTEGER NOT NULL,
    payload    TEXT    NOT NULL,
    UNIQUE (passage_id, position)
);

-- assessment: lượt làm bài đọc (chỉ thêm: trigger chặn UPDATE và DELETE) ------------------------
CREATE TABLE reading_attempt (
    id          INTEGER PRIMARY KEY,
    passage_id  INTEGER NOT NULL REFERENCES reading_passage (id),
    shown_at    TEXT    NOT NULL,
    answered_at TEXT    NOT NULL,
    local_day   TEXT    NOT NULL,
    correct     INTEGER NOT NULL CHECK (correct >= 0),
    total       INTEGER NOT NULL CHECK (total > 0),
    response_ms INTEGER NOT NULL CHECK (response_ms >= 0)
);
CREATE INDEX reading_attempt_passage ON reading_attempt (passage_id);
CREATE INDEX reading_attempt_answered ON reading_attempt (answered_at);

CREATE TABLE reading_answer (
    id          INTEGER PRIMARY KEY,
    attempt_id  INTEGER NOT NULL REFERENCES reading_attempt (id),
    question_id INTEGER NOT NULL REFERENCES reading_question (id),
    choice      TEXT    NOT NULL,
    correct     INTEGER NOT NULL CHECK (correct IN (0, 1)),
    response_ms INTEGER NOT NULL CHECK (response_ms >= 0)
);
CREATE INDEX reading_answer_attempt ON reading_answer (attempt_id);

CREATE TRIGGER reading_attempt_no_update BEFORE UPDATE ON reading_attempt
BEGIN
    SELECT RAISE(ABORT, 'reading_attempt chỉ cho thêm, không sửa');
END;

CREATE TRIGGER reading_attempt_no_delete BEFORE DELETE ON reading_attempt
BEGIN
    SELECT RAISE(ABORT, 'reading_attempt chỉ cho thêm, không xoá');
END;

CREATE TRIGGER reading_answer_no_update BEFORE UPDATE ON reading_answer
BEGIN
    SELECT RAISE(ABORT, 'reading_answer chỉ cho thêm, không sửa');
END;

CREATE TRIGGER reading_answer_no_delete BEFORE DELETE ON reading_answer
BEGIN
    SELECT RAISE(ABORT, 'reading_answer chỉ cho thêm, không xoá');
END;
