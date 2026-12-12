# Đề xuất: Unit Teaching Plan (chờ sếp chốt, chưa làm)

Nguồn: `nhanxet.md` 12/12/2026 mục 8–9. Sếp nhận xét rằng C3 (kết nối kiến thức), C4 (luyện có hướng dẫn) và C5 (bài đọc tổng hợp) nên dùng chung một bản kế hoạch dạy của Unit, và nên chốt khuôn với cơ chế của bản này trước khi làm. Tệp này là đề xuất để sếp quyết. Chưa có code nào theo đề xuất này.

## Đang có gì

- `path_units` v1 (`planner/units.rs`, `ai/coach_schema.rs`): code chọn cửa sổ khoảng 10 ngày học (tối đa 90 mục), Coach nhóm cửa sổ đó thành Unit. Mỗi Unit gồm `title`, `can_do`, `why` và `item_ids` theo thứ tự học. Code kiểm không sót, không trùng, không có mã lạ, cỡ Unit từ 6 đến 30 mục, và mục cần biết trước phải đứng trước. Kết quả lưu ngay ở việc AI, không có bảng riêng.
- Bảng `link` (`from_id`, `to_id`, `kind`, `origin` thuộc `source`/`ai`/`manual`) và bảng `link_dismissed`: liên kết giữa các mục, có ghi nguồn gốc.
- `reading_passage.item_ids`: bài đọc đã ghi những mục mà nó dùng.
- Bài giảng ngữ pháp (`grammar_lesson`) gồm các khối thuộc bộ khối cố định. Bài giảng được soạn trước cho các mẫu sắp học (C2 vòng này).
- Thời gian giới thiệu một mục được đo thật (C1 vòng này). Ngân sách mỗi ngày đã tính cả thời gian này.

## Đề xuất

### 1. Khuôn `unit_plan` v1 (một bản cho mỗi Unit)

| Trường | Ai điền | Code kiểm |
| --- | --- | --- |
| `unit_key` | code | Khoá ổn định gồm id goal, khoá cửa sổ và thứ tự Unit. |
| `item_ids` | lấy từ `path_units` | Giữ nguyên tập mục và thứ tự mà code đã chọn. |
| `objective` | AI | Một câu “Sếp có thể…”, không chứa chữ số, không hứa đỗ thi (giống luật `can_do`). |
| `prior_ids` | code | Mục đã học hoặc đã được Radar xác nhận, có quan hệ với mục trong Unit. AI không thêm vào được. |
| `relations[]` | code và AI | Mỗi quan hệ gồm `{from, to, kind, origin}`. Quan hệ `origin = code` là quan hệ kiểm được: từ chứa chữ Hán, mẫu ngữ pháp dùng từ, chung bộ thủ. Quan hệ `origin = ai` (gần nghĩa, đối lập, cùng tình huống) chỉ được nối hai id có trong `item_ids ∪ prior_ids`, và `kind` phải thuộc một bộ cố định. |
| `anchors[]` | AI | Từ 1 đến 3 câu ví dụ xuyên suốt Unit. Mỗi câu ghi `uses: [id]`. Code kiểm rằng chữ của từng mục trong `uses` có mặt trong câu (so theo dạng gốc và cách đọc). Câu được đánh dấu là do AI điền. |
| `intro_order[]` | AI | Một hoán vị của `item_ids` mà vẫn giữ luật mục cần biết trước đứng trước. |
| `practice[]` | AI | Mỗi bước gồm `{item_ids, form, guided}`. `form` thuộc bộ dạng bài cố định (chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu). `guided` cho biết bước đó có hiện công thức hay gợi ý hay không. |
| `links` | code | Id của bài giảng, bài tập và bài đọc đã soạn cho Unit. Code ghi vào khi các phần này xong. AI không điền. |

Trường nào bị kiểm từ chối thì bỏ riêng trường đó và dùng phần code tự làm (thứ tự của code, không có câu ví dụ xuyên suốt). Chỉ bỏ cả bản khi `item_ids` sai. Luật này giống luật đã áp dụng cho `coach_pace`: lỗi khuôn được sửa một lần; lần thứ hai vẫn sai thì dừng và dùng phần dự phòng.

### 2. Nơi lưu

Đề xuất thêm bảng `unit_plan` bằng migration mới: `unit_key` UNIQUE, `goal_id`, `json`, `schema_version`, `created_at`, `edited_by_user`. Lý do: bản kế hoạch được C3–C5, Hôm nay và Radar cùng đọc, và sếp có thể sửa tay. Dữ liệu trong việc AI thì không đánh dấu được phần sửa tay. Quan hệ do AI đề xuất cũng được ghi vào `link` với `origin = 'ai'` để màn Kanji và màn Ngữ pháp dùng lại. Quan hệ sếp đã gạt bỏ nằm ở `link_dismissed` và không được đề xuất lại.

### 3. Sự kiện kích hoạt

- Ngay sau khi `path_units` của một cửa sổ được lưu, mỗi Unit xếp một việc `unit_plan`. Chỉ xếp cho Unit đang học và Unit kế tiếp; các Unit sau chờ tới lượt.
- Khi Radar xác nhận sếp đã biết một mục: **không soạn lại**. Code chỉ đánh dấu mục đó là `skip_intro` khi dựng buổi học.
- Khi sếp đổi mục tiêu hoặc phạm vi: các bản kế hoạch của cửa sổ cũ hết hiệu lực, và bản mới đi theo `path_units` mới.
- Không gọi AI theo từng lần bấm. Ngắt codex-server thì buổi học chạy như hiện nay.

### 4. C3–C5 dùng bản kế hoạch thế nào

- **C3 · Kết nối kiến thức**: phần giới thiệu mục mới hiện một dòng “liên quan đến …”, lấy từ `relations` (ưu tiên quan hệ do code tìm) và `prior_ids`. Mục tiêu đầu ra của bài học trên Hôm nay lấy từ `objective`.
- **C4 · Luyện có hướng dẫn**: dựng theo `practice`. Bước có `guided = true` không ghi lịch sử FSRS và không tính là bằng chứng sếp tự nhớ. Sau đó là một câu mới, không có gợi ý, chấm như thường.
- **C5 · Bài đọc tổng hợp**: việc `reading_passage` nhận `anchors`, `item_ids` và `objective` làm ngữ cảnh, rồi lưu id bài đọc vào `links`. Mỗi Unit chỉ soạn một bài đọc và dùng lại bài đó.
- Bài giảng ngữ pháp vẫn là phần dùng chung cho mọi người học (soạn một lần). Bản kế hoạch chỉ quyết định trọng tâm và thứ tự hoạt động.

### 5. Làm theo thứ tự nào

1. Khuôn, bảng và phần kiểm, kèm test (chưa gọi AI thật).
2. Lời nhắc, sau đó thử trên 2 Unit thật của giáo trình ngày 12/12/2026 và xem bằng mắt.
3. C3, rồi C4, rồi C5, mỗi phần một vòng nhận xét.

## Câu hỏi cần sếp chốt

1. Có thêm bảng `unit_plan` riêng không, hay giữ kế hoạch trong việc AI như `path_units` hiện nay? Em nghiêng về bảng riêng vì cần chỗ đánh dấu sửa tay.
2. Bộ loại quan hệ AI được đề xuất (`kind`): gần nghĩa, đối lập, cùng tình huống, dễ nhầm. Có cần thêm hay bớt loại nào không?
3. Sếp có muốn sửa tay bản kế hoạch, ví dụ đổi câu ví dụ xuyên suốt hoặc bỏ một quan hệ, không? Nếu có thì cần thêm một màn nhỏ.
4. Luyện có hướng dẫn có nên tính vào thời gian học trong ngày không? Em đề xuất là có, vì đó là thời gian học thật, nhưng không tính là bằng chứng ghi nhớ.
5. Có soạn trước cho Unit kế tiếp không? Soạn trước thì tốn thêm một việc AI cho mỗi Unit, nhưng buổi học không phải chờ.
