# Unit Teaching Plan (sếp chốt ngày 12/12/2026)

Nguồn: `nhanxet.md` ngày 12/12/2026, mục «Chốt Unit Teaching Plan». Đề xuất ban đầu (khuôn v1, nơi lưu, sự kiện, cách C3–C5 dùng kế hoạch) được duyệt kèm các điều chỉnh dưới đây. Tệp này ghi thiết kế đã chốt và tiến độ.

## Trách nhiệm

| Thành phần | Quyết định |
| --- | --- |
| Lộ trình (`planner::score`) | Học gì |
| Path Units (`path_units`) | Nhóm mục thành Unit và thứ tự giữa các Unit |
| Teaching Plan (`unit_plan`) | Thứ tự trình bày và hoạt động **trong** Unit (giữ mục cần biết trước đứng trước) |
| Buổi học hằng ngày | Hôm nay làm tới đâu |
| FSRS | Khi nào ôn lại |

Kế hoạch dạy không thêm bớt mục, không đổi lịch ôn. Không soạn lại sau mỗi câu trả lời. AI lỗi thì buổi học vẫn chạy bằng nội dung hiện có.

## Năm câu hỏi, sếp đã trả lời

1. Có bảng `unit_plan` riêng: lưu phiên bản, trạng thái, nguồn gốc AI và bảo vệ phần sửa tay. Đổi mục tiêu không xoá lịch sử.
2. Giữ các loại quan hệ đang có. Thêm có chọn lọc `grammatical_usage` (từ đi với mẫu ngữ pháp, ưu tiên) và `contrastive_usage`.
3. Sửa tay trong chế độ nâng cao: một nút nhỏ trong chi tiết Unit để thay câu ví dụ, gỡ quan hệ, chỉnh mục tiêu. Không làm màn quản trị lớn.
4. Luyện có hướng dẫn tính vào thời gian học, nhưng không tính là bằng chứng tự nhớ và không cập nhật FSRS như lượt ôn.
5. Soạn trước Unit đang học và Unit kế tiếp; Unit đang học trước. Không soạn hàng loạt.

## Điều chỉnh thiết kế

- **Ba phạm vi quan hệ.** Quan hệ kiến thức dùng chung ở bảng `link`. Quan hệ phục vụ Unit chỉ nằm trong kế hoạch; AI không ghi vào `link`. Quan hệ cá nhân là `personal_confusion` (đang có). Quan hệ sếp đã gạt (`link_dismissed`) không được dùng lại.
- **Kiến thức nền có trạng thái theo kỹ năng**, do code tính: `accessed`, `recognised`, `recalled`, `consolidated`, `weak` (xem `planner/unit_plan.rs`). Đã học không có nghĩa là đã vững.
- **`teaching_points`**: điều sếp cần hiểu nhờ nối các mục. Quan hệ phải được dùng trong một điểm giảng hay một câu ví dụ, nếu không thì bị bỏ. Không ép mọi mục vào một tình huống: mỗi câu ví dụ dùng tối đa 5 mục.
- **Câu ví dụ (anchor) kiểm ba mức**, code chỉ bảo đảm mức đầu: (1) chữ của mục có trong câu (theo chữ, cách đọc, gốc động từ); (2) đúng chức năng, mới có luật cho に/へ (chỉ đích đến cần động từ di chuyển; chỉ người nhận thì không dùng câu di chuyển); (3) câu có thật sự kiểm tra mục đó không: xem bằng mắt.
- **Bằng chứng**: bước `guided` (có gợi ý, được dùng anchor) khác bước `independent` (không gợi ý, không được dùng lại câu anchor, cần ngữ cảnh mới). Bài đọc đã học không phải bài kiểm chứng.
- **Phần phụ thuộc**: bỏ một anchor thì bỏ luôn điểm giảng và bước luyện dựa trên nó. Bỏ mục tiêu thì nơi dùng lấy `can_do` của Unit; bỏ thứ tự thì theo thứ tự lộ trình. Không còn điểm giảng nào thì cả bản bị từ chối (AI sửa một lần như mọi việc khác).
- **Radar** chỉ bỏ phần giới thiệu của kỹ năng đã xác nhận, không bỏ mọi hoạt động của mục (làm ở C3).
- **C3–C5** dùng chung mục tiêu, quan hệ và anchor của kế hoạch; dùng lại `grammar_lesson`, `reading_passage` và các dạng bài hiện có. Bài giảng chuẩn vẫn dùng chung.
- **Giao diện**: kế hoạch chạy bên dưới. Hôm nay và Lộ trình không hiện quan hệ, anchor hay dữ liệu kỹ thuật.
- **Model**: Sol medium lúc đầu (migration `0022`); benchmark Luna medium sau khi có tập mẫu.

## Đã làm (bước 1, ngày 12/12/2026)

- Migration `0022_unit_plan`: bảng `unit_plan` (`unit_key`, `goal_id`, `version`, `schema_version`, `status` active/superseded, `origin` ai/manual/mixed, `job_id`, `model`, `plan`, `edited_fields`). Mỗi Unit chỉ một bản đang dùng. Cài sẵn Sol medium cho loại việc `unit_plan`.
- Khuôn và phần kiểm: `server/src/ai/unit_plan_schema.rs` (lời nhắc ở cùng tệp).
- Lưu, sửa tay, dựng đầu vào, sự kiện xếp việc: `server/src/planner/unit_plan.rs`. `unit_key` gồm mã mục tiêu và mã tập mục của Unit, nên đổi mục tiêu không dùng nhầm kế hoạch cũ.
- Sự kiện: xong `path_units`, xong một `unit_plan`, mở Lộ trình, xong buổi học. Mỗi lần tối đa một việc; việc lỗi không xếp lại.
- Xem bằng mắt: `GET /api/ai/unit-plans` (chỉ đọc).
- Test: `server/tests/unit_plan.rs` và test trong hai tệp trên.

## Bước 2: thử trên hai Unit thật (12/12/2026)

Chạy trên bản sao dữ liệu (không đụng `data/`), Sol medium, mỗi Unit một lần gọi, khoảng 46 giây, không phải sửa lần nào.

- “Đồ vật và hành động”: dạy 見せる qua 本を見る → ともだちに見せる, phân biệt に chỉ người nhận và に chỉ đích đến (上に上げる). Có nhắc luyện cách đọc 拾う vì app đo được sếp còn yếu cách đọc này. Thứ tự giới thiệu đưa chữ Hán (本, 見, 同) lên trước từ chứa nó. Code đã bỏ một quan hệ nối hai mục nền.
- “Sinh hoạt trong căn hộ”: câu ví dụ viết bằng kana ở chỗ sếp chưa học chữ Hán. Phân biệt と (người cùng làm) và で (dụng cụ), nhắc あまり đi với phủ định, nối 以 với 以上 (từ sếp đang yếu cách đọc).
- Lỗi gặp ở cả hai bản: AI gắn `grammatical_usage` cho hai từ thường (上→上げる, 同じ→本, いす→新しい). Đã thêm luật: quan hệ này phải có đúng một đầu là mẫu ngữ pháp. Lời nhắc cũng nói rõ hơn.
- Còn để ý: mục tiêu của Unit 1 khá dài vì gom mọi hoạt động. Chưa thêm luật; xem tiếp ở C3 khi mục tiêu hiện trên Hôm nay.

## C3 · Kết nối kiến thức (12/12/2026, theo nhanxet vòng sau mục 6–9)

- Thẻ “Kết nối kiến thức” trên trang giới thiệu mục mới: đầu đề (tên ngắn của điểm giảng, bản cũ chưa có thì “Nối với điều sếp đã học”), các mục nối nhau (mục đang học cuối), câu ví dụ kèm cách đọc và nghĩa, rồi điểm giảng. Xem trên bản sao dữ liệu thật: 見せる hiện 見る → 〜に → 見せる, câu ともだちにえを見せる。, điểm giảng “に đánh dấu người nhận”.
- Mục tiêu hôm nay lấy từ điểm giảng có mục mới của hôm nay (code chọn, không thêm việc AI hằng ngày), không lấy mục tiêu của cả Unit.
- Kế hoạch chốt theo ngày học (`unit_plan_use`); bằng chứng ghi theo bản đã chốt (`unit_plan_evidence`). “Buổi” ở đây là ngày học, vì luồng học chính không có mã buổi; Lingora Quick cũng theo ngày.
- Điểm yếu → hoạt động: code tính điểm yếu và gửi kèm bảng hoạt động; kế hoạch ghi `addresses`, code kiểm đúng hoạt động. Thêm dạng `kana_input` và `conjugation` cho bước luyện chữa điểm yếu.
- Nút sửa tay nhỏ trong chi tiết Unit: đổi mục tiêu, gỡ câu ví dụ, gỡ quan hệ.
- Kế hoạch soạn trước ngày 12/12/2026 chưa có tên điểm giảng và chưa có `addresses`; không tự soạn lại. Bản mới sẽ có khi Unit kế tiếp được soạn.
- Chưa làm ở C3: Radar bỏ riêng phần giới thiệu của kỹ năng đã xác nhận (để cùng C4, nơi tách bước giới thiệu và bước luyện).

## C4 · Luyện có hướng dẫn và kiểm chứng độc lập (12/12/2026)

- Luồng: giới thiệu mục mới → luyện có hướng dẫn (các bước `guided: true` của kế hoạch đã chốt trong ngày) → câu hỏi thường của thẻ, là bước tự làm. Bước `guided: false` không thành bài riêng: câu hỏi thường của thẻ đã là bước kiểm độc lập.
- Code dựng bài từ dữ liệu của kế hoạch, không gọi AI, chỉ dùng dạng bài sẵn có: khoét mục trong câu ví dụ (chọn đáp án khi đủ ba phương án nhiễu là mục cùng loại trong kế hoạch, không đủ thì gõ đáp án; bỏ へ ↔ に khi câu có động từ di chuyển), gõ cách đọc (`kana_input`), ghép mục với nghĩa, chọn nghĩa khi không có câu. Bước không dựng được (chia thể hay sắp xếp mà không có câu ví dụ) thì bỏ qua, buổi học không bị chặn.
- Trong lúc luyện, điểm giảng và câu ví dụ hiện sẵn. Bài chữa điểm yếu ghi “chữa điểm yếu”. Sếp có thể bỏ luyện để kiểm tra luôn; chọn “kiểm tra luôn” ở trang giới thiệu thì bỏ cả phần luyện của các mục đó.
- Kết quả ghi ở `guided_practice` (migration `0024`) kèm phiên bản kế hoạch: không vào `review_log`, không đổi lịch FSRS, không ghi câu sai, không tính là bằng chứng tự nhớ. Mỗi bước chỉ làm một lần.
- Thời gian luyện là thời gian học trong ngày, và cộng vào phút dự kiến của khối “Học mới” trên Hôm nay (giả định 20 giây một bài, từ 5 lần làm thì dùng trung vị thật).
- Radar bỏ riêng phần giới thiệu của kỹ năng đã xác nhận: chưa làm, chờ sếp quyết. Radar hiện xác nhận từ chỉ bằng bằng chứng nghĩa rồi đánh dấu cả mục là đã biết (`profile::mark_known`), nên mục bị bỏ khỏi mọi hoạt động. Đổi sang từng kỹ năng làm đổi cách Radar và Lộ trình tính mục đã biết, nên cần sếp chọn trước.

## Còn lại

1. C5 · Bài đọc tổng hợp (thời gian đọc cũng vào ngân sách).
2. Nghiệm thu một luồng học đủ, kiểm thời gian và bằng chứng theo phiên bản.
3. Commit, merge, build Docker sau khi đạt.

C6–C8 vẫn để sau.
