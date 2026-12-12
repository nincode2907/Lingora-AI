-- Daily Classroom vòng 2 (C1, nhanxet 12/12): đo thời gian sếp xem trang “Kiến thức mới” (giới thiệu
-- một mục trước khi hỏi), để dự kiến thời gian học mới tính cả phần giảng chứ không chỉ thời gian trả lời
-- thẻ. Chỉ là nhật ký thời gian, không phải lượt trả lời: không đụng lịch ôn FSRS.
CREATE TABLE intro_view (
    id INTEGER PRIMARY KEY,
    item_id INTEGER NOT NULL REFERENCES knowledge_item (id),
    -- Loại mục lúc xem (word, grammar, kanji), để lấy trung vị theo loại không cần nối bảng.
    kind TEXT NOT NULL,
    shown_ms INTEGER NOT NULL CHECK (shown_ms >= 0),
    viewed_at TEXT NOT NULL
);
CREATE INDEX intro_view_kind ON intro_view (kind, viewed_at);
