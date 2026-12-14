# Kế hoạch: Lingora Coach, việc còn lại

Tệp này chỉ còn những việc chưa làm hoặc đang chờ sếp quyết. Các đợt đã làm (đợt 1–6, Knowledge Radar, Experience Refinement, Daily Classroom vòng 1 và 2) được mô tả ở `docs/architecture.md`. Bản đầy đủ có lý do của từng đợt còn trong lịch sử git của tệp này: bản cuối trước khi rút gọn là commit `a3fa310`. Mốc sản phẩm nằm ở `docs/plan.md`, văn mẫu của Coach ở `docs/coach-mau.md`.

Luật giữ nguyên: không viết lại phần lõi học (FSRS, chấm bài, lộ trình), không gọi AI liên tục, và không thêm độ phức tạp khi chưa chứng minh được giá trị.

## Chờ sếp quyết

- Giới hạn cho mức “điều chỉnh trong giới hạn” của nhịp học (ví dụ ±1 từ mỗi ngày không cần duyệt). Hiện vẫn luôn chờ duyệt (sếp chốt 11/12/2026). Xét lại khi đã có dữ liệu đánh giá đề xuất.
- Phần Ngữ pháp đã làm, chờ sếp nghiệm thu: bộ 9 khối bài giảng, 20 nhóm chức năng, ba dạng bài mới (sửa câu sai, chia thể, chọn tình huống).
- “Science Layer rõ hơn nhưng tối giản”: chờ sếp chỉ ra màn nào.

## Unit Teaching Plan (sếp chốt 12/12/2026)

Thiết kế đã chốt, tiến độ và việc còn lại ở `docs/unit-teaching-plan.md`. Đã làm: bước 1 (bảng, khuôn, phần kiểm, sự kiện), bước 2 (thử hai Unit thật), C3 (kết nối kiến thức, mục tiêu hôm nay, chốt bản theo ngày, điểm yếu → hoạt động, sửa tay), C4 (luyện có hướng dẫn rồi tự làm). Tiếp theo: C5, nghiệm thu một luồng học đủ rồi merge (sếp chọn hướng này, nhanxet 12/12/2026 vòng sau mục 10). Không thêm kiến trúc mới trước khi xong vòng học.

## Learning Quality (nhanxet 14/12/2026)

Đã làm (không thêm bảng, không thêm việc AI):

- Thẻ kết nối: câu ví dụ phải chứa mục đang học (câu của điểm giảng thiếu mục thì lấy câu khác của kế hoạch có mục, không có thì không hiện); chữ Hán chỉ nối với từ chứa chính chữ đó; máy chủ chọn `layout` theo quan hệ (`same_kanji`, `contrast`, `grammar`, `context`), giao diện vẽ riêng từng loại, không dùng mũi tên cho mọi loại, chữ Nhật không bẻ dòng. Nghĩa phụ của từ (あまり) gập lại.
- Kế hoạch dạy mới: câu ví dụ của điểm giảng thiếu mục của Unit thì code tách câu khỏi điểm giảng; ghi chú tiếng Anh của mã mẫu bị bỏ khỏi lời tiếng Việt; lời nhắc thêm luật câu ví dụ phục vụ mục mới, chữ Hán nối qua từ ghép, không chép ghi chú tiếng Anh.
- Luyện có hướng dẫn: phương án nhiễu cùng loại từ (động từ với động từ), ưu tiên mục của bước và từ chung chữ Hán (kể cả từ đã học); bước nhiều mục ghi “Bài phân biệt …”; `guided_practice.item_ids` chỉ ghi mục bị khoét.
- Thẻ kanji có «chọn nghĩa» do máy chấm (trục Kanji có dữ liệu từ nay; lượt lật cũ không tính lại).
- Tiến bộ: `hero.started` (mục mới học trong kỳ) hiện cạnh “+N ổn định”.
- Tên mẫu ngữ pháp Việt hoá ở mọi chỗ hiện cho sếp hay gửi Coach (`content::item_label`; `item_label_raw` giữ khoá gốc cho luật に/へ của kế hoạch dạy). Công thức bài giảng đổi N, V… sang “Danh từ”, “Động từ” lúc hiện.
- Coach can thiệp phân nhánh theo kết quả: tự đúng thì ghi nhận, đúng nhờ gợi ý thì củng cố ngắn, sai mới giảng lại.
- Coach cuối buổi có dữ kiện `recovered_today` (từng sai, hôm nay tự đúng), lời nhắc phiên bản 3.
- Dự báo một năm ghi rõ giả định (giây mỗi lượt, ngày mỗi tuần, tỉ lệ nhớ).

Vòng hai (nhanxet 14/12/2026, ba việc P0 và phần hiển thị), chi tiết ở `docs/architecture.md`:

- FSRS Rating Policy: gợi ý lộ một phần đáp án thì câu đúng chấm «Quên» (FSRS coi «Khó» là nhớ thành công); nút «Em đoán thôi» sau câu máy chấm đúng hạ lượt thành «Quên» (bản sửa, lượt gốc giữ nguyên). Đã kiểm mã: mỗi kỹ năng một thẻ, nên chọn nghĩa (nhận diện) và gõ cách đọc (tự nhớ) không chung lịch; không cần đổi cấu trúc thẻ. Không hỏi 4 mức sau mỗi câu, không dùng thời gian trả lời để chấm «Dễ».
- Knowledge-aware Content: từ hỗ trợ sếp chưa học trong câu ví dụ, câu neo và đề bài được chú thích cách đọc, nghĩa từ kho; giới hạn thử nghiệm 1 từ (câu ngắn) hoặc 2 từ; câu neo vượt giới hạn bị tách khỏi điểm giảng. Câu ví dụ ít từ lạ lên trước.
- Forecast Engine: ngày dự kiến, chặng, chương và bảng «nếu học N phút» lấy từ cùng bộ mô phỏng lịch ôn với dự báo một năm (cùng đầu vào); bộ tính theo suất cũ đã bỏ.
- Tổng kết ngày: «Thành quả học tập hôm nay» lấy mục đã tiếp cận làm số chính, kèm chữ Hán học hôm nay; ổn định là dòng phụ. Trục Kanji/Từ vựng/Ngữ pháp hiện riêng lượt tự đánh giá (thẻ lật) cạnh số câu kiểm chứng.
- Phương án nhiễu của luyện có hướng dẫn ưu tiên lỗi nhầm thật của sếp (`personal_confusion`), rồi mục của bước, mục dễ nhầm theo kho, chung chữ Hán.

Còn lại: Kanji Assessment phần ngữ cảnh và hiện bằng chứng «đọc trong từ» (từ thẻ «đọc được» của các từ chứa chữ) ở trục Kanji; C5 bài đọc tổng hợp (dùng chính sách từ hỗ trợ ở trên); tổng kết “làm được gì” cuối buổi (câu mục tiêu kèm bằng chứng); bottom sheet danh sách kiến thức ổn định (C7); đổi nhãn ba chỉ số “Ghi nhớ”; thông báo khi Radar xác nhận một mục; lưu dự báo theo ngày để đối chiếu sai lệch. Kế hoạch dạy đã soạn trước 14/12/2026 không tự soạn lại: phần hiển thị đã sửa ở lúc đọc, câu neo cũ vẫn được chú thích từ hỗ trợ khi hiện.

## Daily Classroom vòng 2 · đợt C (phần còn lại)

| Mã | Việc | Ghi chú |
| --- | --- | --- |
| C5 | Bài đọc tổng hợp theo Unit: mở rộng `reading_passage` bằng id các mục mục tiêu, soạn một lần và dùng lại. | Có phương án dự phòng để không chặn buổi học. Cần Unit Teaching Plan. |
| C6 | Radar: phương án nhiễu cùng loại từ, gần cấp độ, gần nhóm nghĩa; dùng kết quả Daily Classroom đúng loại bằng chứng. | |
| C7 | Tiến bộ: bấm “N kiến thức đã bắt đầu học” để xem danh sách theo loại và trạng thái. Màn Bài học hướng tới thư viện khám phá kiến thức; bộ bài tạo thủ công để ở khu riêng. | |
| C8 | Animation nhẹ ở điểm chuyển giai đoạn của buổi học. Science Layer: kiểm registry và tra nguồn cho Worked Examples, Scaffolding, Cognitive Load Management, Transfer of Learning trước khi thêm. | Phương pháp nào cũng phải tra nguồn trước khi thêm. |

Nghiệm thu bằng giáo trình ngày 12/12/2026 (học mới, ôn nhanh, giảng lại, Radar, tổng kết), và xem bằng mắt bài giảng cùng bài đọc thật.

C1 đóng lại (nhanxet 12/12/2026 vòng sau, mục 3): thời gian chỉ dùng cho ngân sách; mức hiểu lấy từ bằng chứng (Evidence Engine), không từ thời gian xem. Thời gian giới thiệu bắt đầu từ giả định (từ 15 giây, ngữ pháp 60 giây, N3 75 giây, N2/N1 90 giây, kanji 25 giây), chỉ tính lúc tab đang mở, từ 5 lần xem thì trộn dần số đo thật (tối đa 80%). Thời gian luyện có hướng dẫn (C4) đã cộng vào cùng ngân sách; khi làm C5, cộng cả thời gian đọc.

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
