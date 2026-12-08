-- 0002: đánh dấu đơn vị kiến thức không còn trong dữ liệu gốc của lần nạp thành công gần nhất.
-- Ví dụ: từ do bộ nạp cũ nạp sai (dòng JLPT lệch cặp chữ–âm), nay không còn trong danh sách đã
-- đối chiếu. Mục bị đánh dấu không bị xoá: thẻ ôn, nhật ký trả lời và trạng thái mục vẫn giữ,
-- nhưng mục không còn là ứng viên bài mới và không vào hàng đợi ôn.
-- NULL = còn trong dữ liệu gốc; có giá trị = thời điểm (UTC) lần nạp thấy mục đã biến mất.
-- Nạp lại mà mục xuất hiện lại thì cột này được đặt về NULL.

ALTER TABLE knowledge_item ADD COLUMN retired_at TEXT;
