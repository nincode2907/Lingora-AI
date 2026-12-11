-- 0013: thẻ «Hôm nay» tách ba lớp (số liệu trực tiếp do code hiển thị; nhận định và chiến lược do AI
-- viết, mỗi lớp có loại và căn cứ riêng) và nguồn gốc của mọi lời Coach (module `coach`).
-- Chỉ thêm cột. Dòng cũ (trước đợt này) không có `layers`: không dùng làm lời chính nữa, chỉ hiện là
-- «nhận xét sau buổi gần nhất».

-- Thẻ «Hôm nay»:
--   day            ngày địa phương mà thẻ dành cho (YYYY-MM-DD)
--   layers         JSON {"insight": {type, text, evidence_keys, evidence_ids} | null,
--                        "strategy": {type, text, evidence_keys}}
--   context        phiên bản ngữ cảnh lúc xếp việc («2026-12-11|goal:3|logs:120»)
--   prompt_version phiên bản lời nhắc; model, reasoning: model và mức effort đã chạy
ALTER TABLE coach_brief ADD COLUMN day            TEXT;
ALTER TABLE coach_brief ADD COLUMN layers         TEXT;
ALTER TABLE coach_brief ADD COLUMN context        TEXT;
ALTER TABLE coach_brief ADD COLUMN prompt_version INTEGER;
ALTER TABLE coach_brief ADD COLUMN model          TEXT;
ALTER TABLE coach_brief ADD COLUMN reasoning      TEXT;

-- Nhận định: mã sự kiện làm căn cứ (evidence_keys) và mục học liên quan (evidence_ids, JSON mảng id)
-- cạnh chữ căn cứ đã có, cùng nguồn gốc như trên.
ALTER TABLE coach_insight ADD COLUMN evidence_keys  TEXT;
ALTER TABLE coach_insight ADD COLUMN evidence_ids   TEXT;
ALTER TABLE coach_insight ADD COLUMN context        TEXT;
ALTER TABLE coach_insight ADD COLUMN prompt_version INTEGER;
ALTER TABLE coach_insight ADD COLUMN model          TEXT;
ALTER TABLE coach_insight ADD COLUMN reasoning      TEXT;
