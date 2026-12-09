-- 0005: bài học (module `content`) và loại lần chọn mục mới (module `planner`).

CREATE TABLE lesson (
    id           INTEGER PRIMARY KEY,
    lang         TEXT    NOT NULL,
    title        TEXT    NOT NULL,
    basis        TEXT    NOT NULL CHECK (basis IN ('level', 'topic')),
    jlpt_level   INTEGER CHECK (jlpt_level BETWEEN 1 AND 5),
    topic_id     INTEGER REFERENCES knowledge_item (id),
    created_at   TEXT    NOT NULL,
    scheduled_at TEXT                            -- lúc sếp bấm «Thêm vào lịch ôn»
);

CREATE TABLE lesson_item (
    lesson_id INTEGER NOT NULL REFERENCES lesson (id),
    item_id   INTEGER NOT NULL REFERENCES knowledge_item (id),
    position  INTEGER NOT NULL,
    PRIMARY KEY (lesson_id, item_id)
);
CREATE INDEX lesson_item_item ON lesson_item (item_id);

-- daily: từ mới tự chọn mỗi ngày (tính vào giới hạn ngày); lesson: từ của bài sếp thêm vào lịch;
-- kanji: thẻ kanji mở cho chữ trong từ đang học hoặc do sếp bấm «Luyện tập chữ này»;
-- quick: mục mới thêm vào buổi 5 phút.
ALTER TABLE plan_pick ADD COLUMN kind TEXT NOT NULL DEFAULT 'daily';
