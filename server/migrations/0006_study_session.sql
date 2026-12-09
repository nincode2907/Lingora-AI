-- 0006: buổi học (module `motivation`): buổi 5 phút (Lingora Quick).
-- Lượt trả lời trong buổi ghi `review_log.session_id`; tổng kết buổi đếm theo cột này.
-- Chỉ thêm cột (không UPDATE), nên trigger chặn sửa của `review_log` không bị đụng.

CREATE TABLE study_session (
    id            INTEGER PRIMARY KEY,
    kind          TEXT    NOT NULL CHECK (kind IN ('quick')),
    started_at    TEXT    NOT NULL,
    local_day     TEXT    NOT NULL,              -- YYYY-MM-DD theo giờ địa phương
    target_cards  INTEGER NOT NULL,              -- cỡ gói ước cho 5 phút
    plan          TEXT    NOT NULL,              -- JSON: id thẻ theo thứ tự trong gói
    finished_at   TEXT,
    outcome       TEXT CHECK (outcome IN ('more', 'done'))
);

ALTER TABLE review_log ADD COLUMN session_id INTEGER REFERENCES study_session (id);
CREATE INDEX review_log_session ON review_log (session_id);
