-- 0010: chọn model và mức effort cho việc AI (mục #40), ghi lại ai soạn kết quả nào.
-- Chỉ thêm bảng và cột nullable; không sửa hay xoá dữ liệu có sẵn.

-- Cài đặt model/effort. Dòng `kind = '*'` là mức chung; dòng khác là effort riêng của một loại việc
-- (cột `model` để NULL, model theo mức chung). Không có dòng `*` thì dùng mặc định trong mã
-- (`ai::settings::DEFAULT_MODEL`, `DEFAULT_REASONING`).
CREATE TABLE ai_setting (
    kind       TEXT PRIMARY KEY,
    model      TEXT,
    reasoning  TEXT,
    updated_at TEXT NOT NULL,
    CHECK (kind != '*' OR (model IS NOT NULL AND reasoning IS NOT NULL))
);

-- Lần chạy gần nhất của mỗi việc: model, effort đã gửi và thời gian chờ codex-server (ms).
-- Việc chạy trước migration này để NULL (không biết model nào đã soạn).
ALTER TABLE ai_job ADD COLUMN model TEXT;
ALTER TABLE ai_job ADD COLUMN reasoning TEXT;
ALTER TABLE ai_job ADD COLUMN duration_ms INTEGER;
