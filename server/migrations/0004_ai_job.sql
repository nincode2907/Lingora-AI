-- 0004: hàng đợi việc AI chạy ở nền (module `ai`).
-- Mỗi (loại việc, phiên bản khuôn, đầu vào) chỉ có một dòng: đã có kết quả thì không gọi lại.
-- «Soạn lại» do sếp bấm đặt dòng về `pending`; kết quả mới chỉ ghi vào trường do AI soạn,
-- không ghi đè trường sếp đã sửa tay.

CREATE TABLE ai_job (
    id             INTEGER PRIMARY KEY,
    kind           TEXT    NOT NULL,             -- word_enrich, kanji_enrich, topic_tag
    schema_version INTEGER NOT NULL,             -- phiên bản khuôn dữ liệu của loại việc
    input_key      TEXT    NOT NULL,             -- định danh đầu vào, ví dụ item:123
    input          TEXT    NOT NULL,             -- JSON đầu vào lúc xếp hàng
    status         TEXT    NOT NULL DEFAULT 'pending'
                           CHECK (status IN ('pending', 'running', 'done', 'failed')),
    attempts       INTEGER NOT NULL DEFAULT 0,
    next_try_at    TEXT    NOT NULL,             -- chưa tới lúc này thì chưa chạy (lùi lại sau lần lỗi)
    result         TEXT,                         -- JSON đã qua kiểm khuôn
    error          TEXT,                         -- lỗi lần gần nhất
    created_at     TEXT    NOT NULL,
    updated_at     TEXT    NOT NULL,
    finished_at    TEXT,
    UNIQUE (kind, schema_version, input_key)
);
CREATE INDEX ai_job_status ON ai_job (status, next_try_at);
