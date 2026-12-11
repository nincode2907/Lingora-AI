-- Experience Refinement (nhanxet mục 3): một câu điền đúng ngữ pháp nhưng không dùng mẫu đang luyện
-- (ví dụ へ khi bài luyện に chỉ đích đến) vẫn là câu đúng, nhưng không phải bằng chứng về mẫu đó.
-- Lượt làm thử như vậy được đánh dấu để Knowledge Radar không tính là đúng mà cũng không tính là sai.
ALTER TABLE practice_attempt ADD COLUMN off_target INTEGER NOT NULL DEFAULT 0
    CHECK (off_target IN (0, 1));
