-- lingora:foreign_keys_off
-- 0003: thêm loại mục `sentence` (câu ví dụ) và `topic` (chủ đề) vào `knowledge_item`.
-- SQLite không đổi được ràng buộc CHECK tại chỗ, nên dựng lại bảng theo cách 12 bước của SQLite
-- (https://www.sqlite.org/lang_altertable.html#otheralter): bộ chạy migration tắt khoá ngoại trước
-- giao dịch, kiểm `PRAGMA foreign_key_check` trước khi commit rồi bật lại. Mọi cột, id và chỉ mục
-- giữ nguyên nên `item_field`, `link`, `item_state`, `review_card`, `plan_pick` vẫn trỏ đúng mục.

CREATE TABLE knowledge_item_new (
    id         INTEGER PRIMARY KEY,
    lang       TEXT    NOT NULL,
    kind       TEXT    NOT NULL CHECK (kind IN ('word', 'kanji', 'component', 'grammar', 'sentence', 'topic')),
    key        TEXT    NOT NULL,                 -- từ: "chữ viết|cách đọc"; kanji, thành phần: chính chữ đó;
                                                 -- câu: chính câu đó; chủ đề: mã chủ đề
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
