# Kế hoạch: Lingora Coach, việc còn lại

Tệp này chỉ còn những việc chưa làm hoặc đang chờ sếp quyết. Các đợt đã làm (đợt 1–6, Knowledge Radar, Experience Refinement, Daily Classroom vòng 1 và 2) được mô tả ở `docs/architecture.md`. Bản đầy đủ có lý do của từng đợt còn trong lịch sử git của tệp này: bản cuối trước khi rút gọn là commit `a3fa310`. Mốc sản phẩm nằm ở `docs/plan.md`, văn mẫu của Coach ở `docs/coach-mau.md`.

Luật giữ nguyên: không viết lại phần lõi học (FSRS, chấm bài, lộ trình), không gọi AI liên tục, và không thêm độ phức tạp khi chưa chứng minh được giá trị.

## Chờ sếp quyết

- Giới hạn cho mức “điều chỉnh trong giới hạn” của nhịp học (ví dụ ±1 từ mỗi ngày không cần duyệt). Hiện vẫn luôn chờ duyệt (sếp chốt 11/12/2026). Xét lại khi đã có dữ liệu đánh giá đề xuất.
- Phần Ngữ pháp đã làm, chờ sếp nghiệm thu: bộ 9 khối bài giảng, 20 nhóm chức năng, ba dạng bài mới (sửa câu sai, chia thể, chọn tình huống).
- “Science Layer rõ hơn nhưng tối giản”: chờ sếp chỉ ra màn nào.

## Unit Teaching Plan (sếp chốt 12/12/2026)

Thiết kế đã chốt, tiến độ và việc còn lại ở `docs/unit-teaching-plan.md`. Đã làm: bước 1 (bảng, khuôn, phần kiểm, sự kiện), bước 2 (thử hai Unit thật), C3 (kết nối kiến thức, mục tiêu hôm nay, chốt bản theo ngày, điểm yếu → hoạt động, sửa tay). Tiếp theo: C4, C5, nghiệm thu một luồng học đủ rồi merge (sếp chọn hướng này, nhanxet 12/12/2026 vòng sau mục 10). Không thêm kiến trúc mới trước khi xong vòng học.

## Daily Classroom vòng 2 · đợt C (phần còn lại)

| Mã | Việc | Ghi chú |
| --- | --- | --- |
| C4 | Luyện có hướng dẫn bằng các dạng bài sẵn có (cho xem công thức, ví dụ, gợi ý), sau đó kiểm bằng một câu mới không có trợ giúp. | Kết quả có hướng dẫn không tính là bằng chứng tự nhớ và không ghi lịch sử FSRS. Cần Unit Teaching Plan. |
| C5 | Bài đọc tổng hợp theo Unit: mở rộng `reading_passage` bằng id các mục mục tiêu, soạn một lần và dùng lại. | Có phương án dự phòng để không chặn buổi học. Cần Unit Teaching Plan. |
| C6 | Radar: phương án nhiễu cùng loại từ, gần cấp độ, gần nhóm nghĩa; dùng kết quả Daily Classroom đúng loại bằng chứng. | |
| C7 | Tiến bộ: bấm “N kiến thức đã bắt đầu học” để xem danh sách theo loại và trạng thái. Màn Bài học hướng tới thư viện khám phá kiến thức; bộ bài tạo thủ công để ở khu riêng. | |
| C8 | Animation nhẹ ở điểm chuyển giai đoạn của buổi học. Science Layer: kiểm registry và tra nguồn cho Worked Examples, Scaffolding, Cognitive Load Management, Transfer of Learning trước khi thêm. | Phương pháp nào cũng phải tra nguồn trước khi thêm. |

Nghiệm thu bằng giáo trình ngày 12/12/2026 (học mới, ôn nhanh, giảng lại, Radar, tổng kết), và xem bằng mắt bài giảng cùng bài đọc thật.

C1 đóng lại (nhanxet 12/12/2026 vòng sau, mục 3): thời gian chỉ dùng cho ngân sách; mức hiểu lấy từ bằng chứng (Evidence Engine), không từ thời gian xem. Thời gian giới thiệu bắt đầu từ giả định (từ 15 giây, ngữ pháp 60 giây, N3 75 giây, N2/N1 90 giây, kanji 25 giây), chỉ tính lúc tab đang mở, từ 5 lần xem thì trộn dần số đo thật (tối đa 80%). Khi làm C4 và C5, cộng thời gian luyện có hướng dẫn và thời gian đọc vào cùng ngân sách.

C2 (kiểm kiến thức): bảng chia theo checklist riêng của từng thể, kèm ngoại lệ của thể đó; luật câu hỏi một đáp án: “có đúng một đáp án hợp lệ theo yêu cầu của đề”, không cấm へ và に cùng xuất hiện.

## Coach và Chat

- Ngữ cảnh của chat chưa lấy từ thẻ đang ôn, bài học và bài đọc. Hiện chỉ có mẫu ngữ pháp và chữ Hán đang mở.
- Giữ tiêu điểm bàn phím trong tấm trò chuyện.
- Chỉ báo Science cho cặp dễ nhầm và cho mục mới chưa được đặt vào màn nào.
- Chạy chat với codex-server thật bằng bộ 24 tình huống: `node scripts/coach-chat-cases.mjs --api http://127.0.0.1:16281 --out báo-cáo.json`, chạy trên bản xem thử, không chạy trên `data/` thật. Chỉ bàn tối ưu độ trễ (“Fast Path”) sau khi có số p50/p90 thật.
- Xem bằng mắt khoảng 10 Unit do AI nhóm (tên, “Sếp có thể…”, lý do), và so Luna Low với Sol Medium. Chưa thêm bộ kiểm ngữ nghĩa.
- Cột mốc nhiều tầng (nỗ lực, thói quen, kiến thức, năng lực), không quy thành điểm. Làm khi sếp muốn.

## Lộ trình và dự báo

- Mức độ tin cậy “được hiệu chỉnh” của dự báo: cần lưu các dự báo cũ để đối chiếu với kết quả thật.
- Lớp “đánh giá chất lượng lời tư vấn” của `coach_pace`.
- Vòng kiểm chứng chiến lược. Mỗi đề xuất của Coach đi qua năm bước: quan sát, giả thuyết, can thiệp, kiểm chứng, kết luận. Code thu số liệu trước và sau thời gian áp dụng (tỉ lệ nhớ, số lỗ hổng còn mở, thời gian ôn). AI đọc kết quả rồi kết luận giữ, chỉnh hay bỏ đề xuất. Việc này dựa trên phần “Coach nhớ đề xuất và đánh giá lại” đã có, và làm khi đã đủ vài tuần dữ liệu.

## Ngữ pháp và đọc hiểu

- Đổi model soạn bài giảng sang `gpt-6.2-sol` khi codex-server gọi được model đó; hiện đang dùng `gpt-6-sol` medium.
- Để sau: AI chấm câu tự do, dịch Việt–Nhật, tự đặt câu, hội thoại.
- Reading Studio (đợt 6) chưa được nghiệm thu trên điện thoại.

## Ngoài phạm vi 2.0 (chỉ ghi lại, chưa làm)

Tự phân tích video YouTube; IRT và Bayesian Knowledge Tracing; đánh giá lại toàn bộ trình độ. Rút gọn cả một Unit, bỏ cả một cấp JLPT hay đổi mục tiêu vẫn cần sếp duyệt như cũ.
