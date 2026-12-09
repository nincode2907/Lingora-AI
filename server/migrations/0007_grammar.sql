-- 0007: ngữ pháp, bài tập động và học từ lỗi sai (Mốc 3).
-- Chỉ thêm cột và bảng mới (không dựng lại bảng nào): `knowledge_item.kind` đã có sẵn loại 'grammar'
-- từ migration 0001.

-- Bài học có loại mục: 'word' (bài từ vựng, mặc định) hoặc 'grammar' (bài mẫu ngữ pháp).
ALTER TABLE lesson ADD COLUMN item_kind TEXT NOT NULL DEFAULT 'word';

-- content: bài tập do AI sinh theo khuôn cố định (JSON trong `payload`), lưu để dùng lại ----------
-- kind: choice (chọn đáp án), cloze (điền chỗ trống), matching (ghép cặp), ordering (sắp xếp câu).
-- purpose: practice (luyện mẫu `item_id`), contrast (bài đối chiếu `item_id` với `contrast_with`).
-- Bài cũ bị thay khi AI soạn lại thì đặt `retired_at` (không xoá: lượt sai cũ còn trỏ tới).
CREATE TABLE exercise (
    id             INTEGER PRIMARY KEY,
    item_id        INTEGER NOT NULL REFERENCES knowledge_item (id),
    kind           TEXT    NOT NULL CHECK (kind IN ('choice', 'cloze', 'matching', 'ordering')),
    purpose        TEXT    NOT NULL DEFAULT 'practice' CHECK (purpose IN ('practice', 'contrast')),
    payload        TEXT    NOT NULL,
    origin         TEXT    NOT NULL CHECK (origin IN ('ai', 'manual')),
    schema_version INTEGER NOT NULL,
    contrast_with  INTEGER REFERENCES knowledge_item (id),
    created_at     TEXT    NOT NULL,
    retired_at     TEXT
);
CREATE INDEX exercise_item ON exercise (item_id, purpose);

-- Đáp án hợp lệ thêm sau bằng nút «tính là đúng» (luôn origin 'manual'). cloze: chữ đã gõ;
-- ordering: mảng JSON thứ tự các mảnh.
CREATE TABLE exercise_answer (
    exercise_id INTEGER NOT NULL REFERENCES exercise (id),
    answer      TEXT    NOT NULL,
    origin      TEXT    NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual')),
    created_at  TEXT    NOT NULL,
    PRIMARY KEY (exercise_id, answer)
);

-- Bài đối chiếu giữa hai mẫu dễ nhầm (item_a < item_b).
CREATE TABLE contrast_note (
    item_a         INTEGER NOT NULL REFERENCES knowledge_item (id),
    item_b         INTEGER NOT NULL REFERENCES knowledge_item (id),
    explanation_vi TEXT    NOT NULL,
    created_at     TEXT    NOT NULL,
    PRIMARY KEY (item_a, item_b)
);

-- Liên kết do AI đề xuất mà sếp đã gỡ: AI soạn lại không được thêm lại.
CREATE TABLE link_dismissed (
    from_id    INTEGER NOT NULL REFERENCES knowledge_item (id),
    to_id      INTEGER NOT NULL REFERENCES knowledge_item (id),
    kind       TEXT    NOT NULL,
    created_at TEXT    NOT NULL,
    PRIMARY KEY (from_id, to_id, kind)
);

-- memory: lượt trả lời chỉ thêm. Ảnh chụp thẻ trước khi trả lời để «tính là đúng» xếp lại lịch
-- như thể đã trả lời «Được» ngay từ đầu. Chỉ thêm cột (không UPDATE), trigger chặn sửa không bị đụng.
ALTER TABLE review_log ADD COLUMN card_before TEXT;

-- Bản sửa của «tính là đúng»: không sửa dòng nhật ký gốc, chỉ ghi thêm một dòng ở đây.
CREATE TABLE review_override (
    id                   INTEGER PRIMARY KEY,
    log_id               INTEGER NOT NULL UNIQUE REFERENCES review_log (id),
    old_rating           INTEGER NOT NULL,
    new_rating           INTEGER NOT NULL,
    due_after            TEXT    NOT NULL,
    stability_after      REAL    NOT NULL,
    difficulty_after     REAL    NOT NULL,
    scheduled_days_after INTEGER NOT NULL,
    saved_answer         INTEGER NOT NULL DEFAULT 0,   -- 1: câu trả lời được lưu thành đáp án hợp lệ
    created_at           TEXT    NOT NULL
);

-- assessment: mỗi câu sai tự chấm có một dòng. AI phân tích nhóm lỗi và nguyên nhân ở nền.
-- status: pending (chờ phân tích), analyzed, cancelled (sếp bấm «tính là đúng»).
CREATE TABLE mistake (
    id               INTEGER PRIMARY KEY,
    log_id           INTEGER NOT NULL UNIQUE REFERENCES review_log (id),
    card_id          INTEGER NOT NULL REFERENCES review_card (id),
    item_id          INTEGER NOT NULL REFERENCES knowledge_item (id),
    exercise_id      INTEGER REFERENCES exercise (id),
    exercise_type    TEXT    NOT NULL,
    given            TEXT    NOT NULL,              -- câu sếp trả lời (chữ, hoặc JSON với ordering, matching)
    expected         TEXT    NOT NULL,              -- đáp án để hiện lại
    status           TEXT    NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'analyzed', 'cancelled')),
    category         TEXT,
    cause            TEXT,
    confused_item_id INTEGER REFERENCES knowledge_item (id),
    created_at       TEXT    NOT NULL,
    analyzed_at      TEXT
);
CREATE INDEX mistake_item ON mistake (item_id);

-- profile: số lỗi theo (mục, nhóm lỗi). Đủ 3 lỗi cùng nhóm thì AI giảng lại theo cách khác.
CREATE TABLE item_error (
    item_id  INTEGER NOT NULL REFERENCES knowledge_item (id),
    category TEXT    NOT NULL,
    count    INTEGER NOT NULL DEFAULT 0 CHECK (count >= 0),
    last_at  TEXT    NOT NULL,
    PRIMARY KEY (item_id, category)
);

-- planner: câu kiểm tra lại hẹn sang ngày sau (`due_day` theo giờ địa phương, YYYY-MM-DD) cho mẫu
-- bị nhầm với `pair_item_id`. Mỗi cặp (mục, mẫu nhầm) chỉ có một lần hẹn chưa làm.
CREATE TABLE recheck (
    id           INTEGER PRIMARY KEY,
    item_id      INTEGER NOT NULL REFERENCES knowledge_item (id),
    pair_item_id INTEGER NOT NULL REFERENCES knowledge_item (id),
    mistake_id   INTEGER NOT NULL UNIQUE REFERENCES mistake (id),
    exercise_id  INTEGER REFERENCES exercise (id),    -- câu gốc bị sai (dự phòng khi chưa có bài đối chiếu)
    due_day      TEXT    NOT NULL,
    created_at   TEXT    NOT NULL,
    done_at      TEXT
);
CREATE UNIQUE INDEX recheck_open ON recheck (item_id, pair_item_id) WHERE done_at IS NULL;
CREATE INDEX recheck_due ON recheck (due_day) WHERE done_at IS NULL;
