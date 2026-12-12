-- memory: phân loại từng lần xem trang giới thiệu (nhanxet 12/12/2026, C1). Chỉ thêm cột.
--   full: đọc bình thường; skim: lướt (ngắn hơn hẳn thời lượng dự kiến); skip: bấm “Sếp biết rồi? Kiểm tra
--   luôn”; long: để trang mở quá lâu (đã chặn ở mức trần, phần dư coi là rời máy).
-- Chỉ lần `full` dùng để hiệu chỉnh thời lượng; mọi lần vẫn tính vào thời gian học trong ngày (đã chặn trần).
ALTER TABLE intro_view ADD COLUMN quality TEXT NOT NULL DEFAULT 'full'
    CHECK (quality IN ('full', 'skim', 'skip', 'long'));
-- Cấp JLPT của mục lúc xem (độ khó): thời lượng dự kiến khác nhau theo cấp.
ALTER TABLE intro_view ADD COLUMN level INTEGER;
