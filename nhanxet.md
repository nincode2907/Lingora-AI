Sếp, lần này em thấy có ba vấn đề đáng quan tâm. Trong đó, lỗi bài tập は và が nghiêm trọng nhất, vì **AI tạo bài sai nhưng người học lại bị đánh giá là quên kiến thức, ảnh hưởng ngược đến FSRS, Evidence Engine và lộ trình**.

Em đồng ý với các đề xuất của Codex, nhưng muốn điều chỉnh để giải quyết vấn đề một cách tổng quát, thay vì chỉ sửa những trường hợp vừa phát hiện.

## **1. Ôn sớm — đúng về cơ chế, nhưng cần xem lại mục đích**

Thứ tự hiện tại của Lingora Quick:

| Ưu tiên | Hoạt động                 | Nhận xét                     |
| ------- | ------------------------- | ---------------------------- |
| 1       | Ôn thẻ đến hạn            | Đúng                         |
| 2       | Học mới trong suất ngày   | Đúng nếu có giới thiệu trước |
| 3       | Ôn sớm thẻ có độ nhớ thấp | Hợp lý nếu còn thời gian     |

Tuy nhiên, mục tiêu của Quick là giúp người dùng duy trì thói quen học trong 5 phút, không phải bằng mọi giá lấp đầy 5 phút bằng flashcard.

Nếu đã ôn hết thẻ đến hạn, em muốn Lingora có thêm những lựa chọn hữu ích:

- Củng cố đúng kỹ năng đang yếu.
- Luyện phân biệt hai kiến thức dễ nhầm.
- Vận dụng kiến thức vừa học trong một câu mới.
- Ôn sớm khi không có hoạt động nào phù hợp hơn.

Không cần gọi AI thêm. Code có thể chọn hoạt động từ Teaching Plan và ngân hàng bài tập hiện có.

Đặc biệt, cần phân biệt **ôn sớm để củng cố** và **kiểm chứng trí nhớ dài hạn**. Một câu trả lời đúng ngay sau buổi học không được dùng để xác nhận người học đã ghi nhớ ổn định.

### **Từ chưa học trong bài ghép cặp**

Việc bổ sung chú thích cho các mảnh ghép và bài sắp xếp là đúng.

Nhưng em chưa đồng ý với quy tắc không chú thích tất cả phương án lựa chọn vì chúng thường là đáp án.

Cần căn cứ vào **kỹ năng đang kiểm tra**.

| Bài kiểm tra         | Chú thích phù hợp                                    |
| -------------------- | ---------------------------------------------------- |
| Kiểm tra nghĩa từ    | Không hiện nghĩa của đáp án                          |
| Kiểm tra cách đọc    | Không hiện furigana của từ mục tiêu                  |
| Kiểm tra trợ từ      | Có thể giải thích nghĩa từ vựng hỗ trợ               |
| Kiểm tra sắp xếp câu | Có thể chú thích từ chưa học nếu không làm lộ thứ tự |
| Kiểm tra đọc hiểu    | Tùy chế độ học hoặc luyện thi                        |

Ví dụ, nếu đang kiểm tra trợ từ に chỉ nơi tồn tại, người học không nên trả lời sai chỉ vì chưa biết 部屋 là căn phòng hay 机 là cái bàn.

LUYỆN NGỮ PHÁP · に CHỈ NƠI TỒN TẠI

**Trong phòng có một cái bàn.**

# **部屋（　）机があります。**

部屋（へや）

机（つくえ）

に

で

を

Chú thích từ vựng không làm lộ kiến thức ngữ pháp đang được kiểm tra.

Đây là nguyên tắc em muốn áp dụng toàn hệ thống: **hỗ trợ những kiến thức ngoài mục tiêu, không tiết lộ kiến thức đang được kiểm tra.**

## **2. Học nhiều hơn thì lộ trình ngắn lại — rất nên làm**

Đây là tính năng em đánh giá cao về khả năng tạo động lực. Nó phù hợp với ý tưởng trước đây của sếp: người dùng cần nhìn thấy tác động của những nỗ lực nhỏ lên mục tiêu dài hạn.

Hiện tại Lingora cho người dùng xem tương lai qua Simulator, nhưng chưa cho thấy tương lai đó thay đổi như thế nào sau những gì họ thực sự làm hôm nay.

Em muốn bổ sung **Living Roadmap — Lộ trình sống**.

### **Trường hợp người dùng học vượt kế hoạch**

**Lingora Coach**

Lộ trình vừa được cập nhật

# **Nỗ lực hôm nay đã đưa sếp đến gần mục tiêu hơn.**

## **Sớm hơn 3 ngày**

Dự báo trước đó

~~08/03/2029~~

Dự báo mới

## **05/03/2029**

Đã tiếp cận thêm 6 kiến thức ngoài kế hoạch.

Mục tiêu 20 phút mỗi ngày vẫn được giữ nguyên.

Đây là thay đổi dự báo, không phải cam kết ngày hoàn thành.

Concept minh họa với số liệu giả định.

Thông báo như vậy có giá trị hơn nhiều so với thông báo "Hôm nay đã học thêm 6 thẻ".

Người dùng thấy được nỗ lực của mình đang tác động đến mục tiêu.

### **Không chỉ học nhiều hơn mới khiến lộ trình thay đổi**

| Sự kiện                   | Phản ứng của Lingora                     |
| ------------------------- | ---------------------------------------- |
| Học vượt kế hoạch         | Cập nhật phạm vi còn lại                 |
| Ghi nhớ tốt hơn dự kiến   | Có thể giảm tải ôn trong tương lai       |
| Radar xác nhận kiến thức  | Rút ngắn những hoạt động không cần thiết |
| Học ngoài ứng dụng        | Kiểm chứng rồi cập nhật lộ trình         |
| Tốc độ học được cải thiện | Hiệu chỉnh dự báo                        |
| Thường xuyên quên         | Tăng thời gian củng cố                   |
| Nghỉ học nhiều ngày       | Tính lại khả năng hoàn thành             |
| Đổi thời gian học         | Mô phỏng chiến lược mới                  |

Đây là cách khiến lộ trình thực sự thích ứng theo người dùng.

### **2.1. Nhưng không được quy mọi thay đổi dự báo cho việc học thêm**

Ví dụ, ngày hoàn thành sớm hơn ba ngày có thể do nhiều nguyên nhân:

- Người dùng học thêm kiến thức.
- Tốc độ trả lời được hiệu chỉnh.
- FSRS thay đổi lịch ôn.
- Thuật toán dự báo vừa được cập nhật.

Chỉ so sánh ngày hôm qua và hôm nay chưa đủ để khẳng định nguyên nhân.

Em đề xuất chạy phép so sánh giữ nguyên các giả định khi cần xác định tác động của việc học thêm.

Nếu chưa tách được nguyên nhân, Coach chỉ nên nói:

> Dự báo mới sớm hơn ba ngày so với hôm qua. Hôm nay sếp cũng đã học thêm sáu kiến thức ngoài kế hoạch.

Không khẳng định sáu kiến thức đó là nguyên nhân duy nhất.

### **2.2. Lưu Forecast Snapshot**

Đồng ý thêm migration mới. Nhưng không nên chỉ lưu ngày dự kiến hoàn thành.

| Trường đề xuất         | Mục đích                     |
| ---------------------- | ---------------------------- |
| `snapshot_date`        | Ngày ghi nhận                |
| `forecast_version`     | Phiên bản thuật toán         |
| `goal_version`         | Mục tiêu đang sử dụng        |
| `daily_minutes`        | Ngân sách học                |
| `study_days_per_week`  | Nhịp học                     |
| `remaining_items`      | Phạm vi kiến thức còn lại    |
| `review_backlog`       | Thẻ ôn tồn                   |
| `estimated_completion` | Ngày dự kiến hoàn thành      |
| `confidence_level`     | Mức độ tin cậy               |
| `input_hash`           | Đối chiếu giả định tính toán |

Nên lưu một snapshot tổng kết mỗi ngày và thêm snapshot khi có thay đổi quan trọng, không cần lưu sau mỗi câu trả lời.

Việc này còn giải quyết một vấn đề đã tồn tại trước đây: Codex không thể dựng lại dự báo ngày 12/12 để giải thích vì sao số liệu thay đổi.

### **2.3. Biểu đồ tiến độ hướng tới mục tiêu**

HÀNH TRÌNH ĐẾN MỤC TIÊU · MINH HỌA

# **12 ngày**

Đã rút ngắn dự báo trong tuần qua.

0 ngày4 ngày8 ngày12 ngày16 ngàyT2T3T4T5T6T7CN

Số liệu giả định, chỉ minh họa các snapshot có thể so sánh với nhau.

Không cần đưa biểu đồ này ra mặc định. Có thể đặt trong màn Tiến bộ hoặc chi tiết Chiến lược.

Màn Hôm nay chỉ cần một câu thông báo khi có thay đổi đáng kể. Tránh biến việc học thành cuộc đua rút ngắn ngày hoàn thành khiến người dùng học quá sức.

## **3. Bài tập は và が — vấn đề nghiêm trọng nhất**

Codex đã rà 16 bài sửa câu sai và phát hiện hai bài không thực sự sai.

Đã rà soát

# **16 bài**

Phát hiện lỗi

# **2 bài**

Tỷ lệ trong mẫu

# **12,5%**

Hai lỗi trong 16 bài là tín hiệu đáng lo ngại. Tuy nhiên, chưa thể suy rộng rằng 12,5% toàn bộ ngân hàng bài tập Lingora bị lỗi.

### **Tại sao hai câu đều đúng?**

## **妹はご飯を食べます。**

Em gái tôi ăn cơm.

は đưa em gái ra làm chủ đề của câu.

## **妹がご飯を食べます。**

Em gái tôi ăn cơm.

が đánh dấu chủ ngữ, có thể dùng để xác định ai thực hiện hành động tùy ngữ cảnh.

Cả hai câu đều đúng ngữ pháp. Cần có ngữ cảnh hoặc yêu cầu cụ thể mới đánh giá được trợ từ nào phù hợp hơn.

Nếu muốn kiểm tra が, AI có thể tạo tình huống rõ ràng hơn:

KIỂM TRA TRỢ TỪ が

**A:** 誰がご飯を食べますか。

Ai ăn cơm?\
**B:** 妹（　）ご飯を食べます。

Em gái tôi ăn cơm.

は

が

を

Yêu cầu: chọn trợ từ phù hợp nhất để trả lời câu hỏi xác định ai thực hiện hành động.

Đây là bài kiểm tra cách sử dụng trợ từ theo ngữ cảnh, thay vì tuyên bố một câu đúng ngữ pháp là câu sai.

## **4. Không nên chỉ cấm AI tạo bài は↔が**

Em đồng ý với việc tạm thời loại bỏ dạng bài sửa câu sai chỉ thay は bằng が hoặc ngược lại khi không có ngữ cảnh phân biệt.

Nhưng hiện tượng này còn xảy ra ở nhiều nhóm ngữ pháp khác.

| Nhóm dễ phát sinh lỗi     | Nguyên nhân                          |
| ------------------------- | ------------------------------------ |
| は và が                    | Khác trọng tâm thông tin             |
| に và へ                    | Có trường hợp thay thế được nhau     |
| から và ので                  | Khác sắc thái diễn đạt nguyên nhân   |
| だけ và しか                  | Cần xét cả cấu trúc phủ định         |
| Thể thường và thể lịch sự | Phụ thuộc ngữ cảnh giao tiếp         |
| Các trật tự từ trong câu  | Tiếng Nhật có độ linh hoạt nhất định |
| Câu lược bỏ chủ ngữ       | Có thể hoàn toàn tự nhiên            |

Nếu cứ phát hiện lỗi nào rồi viết thêm một luật cấm riêng cho lỗi đó, validator sẽ ngày càng phức tạp nhưng vẫn không đảm bảo chất lượng.

Em muốn phân biệt ba loại câu hỏi.

| Loại                       | Yêu cầu chấm                                                           |
| -------------------------- | ---------------------------------------------------------------------- |
| Sửa lỗi ngữ pháp           | Câu gốc phải thực sự sai                                               |
| Luyện mẫu mục tiêu         | Có thể có cách diễn đạt khác đúng, nhưng đề yêu cầu sử dụng mẫu cụ thể |
| Chọn cách diễn đạt phù hợp | Phải cung cấp đủ ngữ cảnh                                              |

Trong schema bài tập có thể bổ sung những trường như:

```
{
  "exercise_type": "sentence_correction",
  "assessment_intent": "grammar_error",
  "target_knowledge_id": "...",
  "context": "...",
  "accepted_answers": [],
  "error_reason": "...",
  "correction_reason": "..."
}
```

Đây là schema đề xuất. Việc AI cung cấp lý do không tự động chứng minh lý do đó đúng, nhưng giúp kiểm duyệt và tìm lỗi dễ hơn.

## **5. Nút báo bài sai — đồng ý, nhưng cần thiết kế lại**

Em nghĩ đây là tính năng bắt buộc đối với một nền tảng sử dụng AI để soạn nội dung giáo dục.

Tuy nhiên, người dùng có thể nghi ngờ câu hỏi sai trong khi thực tế câu hỏi đúng. Vì vậy không nên cứ bấm báo lỗi là xóa bài khỏi ngân hàng dùng chung.

Em đề xuất đặt tên thân thiện hơn: **Bài này có vấn đề?**

LINGORA · KẾT QUẢ BÀI TẬP

# **妹はご飯を食べます。**

Chưa đúng theo đáp án của bài

Đáp án dự kiến: 妹がご飯を食べます。 Bài này có vấn đề?

Prototype tương tác, không gửi báo cáo đến Lingora thật.

### **Cơ chế xử lý bên dưới**

**Người dùng báo lỗi bài tập**

**Tạm cách ly kết quả**

Không tính vào đánh giá khi đang tranh chấp

**Kiểm tra đề, đáp án và ngữ cảnh**

Code, AI reviewer hoặc kiểm duyệt thủ công

**Xác nhận bài lỗi**

Vô hiệu hóa bài, sửa kết quả và chuẩn bị bài thay thế.

**Bài hợp lệ**

Giải thích rõ cho người học và xử lý kết quả theo chính sách đã công bố.

Đối với phiên bản cá nhân hiện tại của sếp, có thể cho phép bỏ bài ngay. Khi thương mại hóa, một báo cáo của người dùng không nên tự động vô hiệu hóa bài tập cho tất cả khách hàng.

## **6. Hoàn tác FSRS cần cẩn thận hơn**

Codex đề xuất bỏ lượt vừa rồi và đưa thẻ trở về lịch cũ.

Điều này đúng nếu người dùng báo lỗi ngay sau khi trả lời và chưa có lượt ôn tiếp theo trên cùng thẻ.

Nhưng hãy xét tình huống:

1. **08:00 — Bài tập sai đề**

   Người dùng bị đánh giá Again.
2. **08:05 — Ôn lại**

   Người dùng trả lời đúng.
3. **12:00 — Ôn thêm**

   FSRS tiếp tục cập nhật lịch.
4. **13:00 — Phát hiện bài đầu tiên sai đề**

   Nếu chỉ khôi phục trạng thái lúc 08:00, các kết quả hợp lệ sau đó sẽ bị mất tác dụng.

Vì vậy, giải pháp an toàn hơn là:

- Giữ nhật ký trả lời gốc để truy vết.
- Đánh dấu lượt sai đề là không hợp lệ.
- Tính lại trạng thái FSRS của thẻ từ những lượt hợp lệ nếu cần.
- Cập nhật lại Evidence Engine, lỗ hổng và thống kê bị ảnh hưởng.
- Kiểm tra hiệu lực của các nhận định Coach dựa trên lượt đó.

Không cần viết lại FSRS Engine, nhưng cần cơ chế vô hiệu hóa sự kiện học tập một cách nhất quán.

Đặc biệt, thời gian người dùng đã bỏ ra vẫn là thời gian học thực tế. Không nên xóa luôn số phút đã học chỉ vì câu hỏi bị lỗi.

## **7. Lingora cần một lớp kiểm soát chất lượng nội dung AI**

Đến thời điểm hiện tại, em thấy chúng ta nên đầu tư vào **Content Quality Gate** thay vì tiếp tục bổ sung validator riêng lẻ mỗi khi phát hiện lỗi.

**AI Generator**

Tạo bài giảng và bài tập.

**Schema Validator**

Kiểm tra định dạng, ID, cấu trúc, loại từ.

**Semantic Quality Check**

Kiểm đáp án, ngữ cảnh, mục tiêu và sự mơ hồ.

**Question Bank**

Lưu bài đạt yêu cầu và tái sử dụng.

**Learner Feedback**

Phát hiện lỗi trong quá trình học thật.

**Repair & Regression**

Sửa nội dung, tích lũy trường hợp kiểm thử.

Không nhất thiết gọi thêm AI kiểm tra mọi câu hỏi đơn giản. Có thể ưu tiên kiểm tra bằng model mạnh đối với những dạng có rủi ro cao.

| Loại nội dung          | Mức kiểm tra đề xuất              |
| ---------------------- | --------------------------------- |
| Chọn nghĩa từ đơn giản | Code và dữ liệu từ điển           |
| Gõ cách đọc            | Code và danh sách cách đọc hợp lệ |
| Chia thể động từ       | Quy tắc xác định                  |
| Sửa câu sai            | Kiểm tra ngữ nghĩa kỹ             |
| Phân biệt trợ từ       | Kiểm tra ngữ cảnh                 |
| Sắp xếp câu            | Kiểm tra nhiều trật tự hợp lệ     |
| Đọc hiểu               | Kiểm tra đáp án và dẫn chứng      |

Chi phí kiểm duyệt nội dung dùng chung có thể chấp nhận được vì bài tập được soạn một lần và sử dụng nhiều lần.

Tuy nhiên, ngay cả khi dùng model mạnh làm reviewer cũng không đảm bảo phát hiện được mọi lỗi. Phản hồi từ người học và kiểm duyệt chuyên môn vẫn cần thiết.

## **8. Tính năng này còn giúp tăng niềm tin vào Lingora**

Hãy hình dung người dùng phát hiện app chấm sai và gửi phản hồi.

Sau khi xác nhận lỗi, Coach có thể thông báo:

**Lingora Coach**

**Sếp đã đúng về câu hỏi lúc nãy.**

Cả は và が đều có thể sử dụng trong câu đó tùy ngữ cảnh. Bài tập chưa cung cấp đủ thông tin để yêu cầu một đáp án duy nhất.

Đã loại kết quả sai đề khỏi đánh giá.

Đã điều chỉnh lại lịch ôn bị ảnh hưởng.

Đã loại bài tập lỗi khỏi buổi học tiếp theo.

Cảm ơn sếp đã giúp em cải thiện chất lượng bài học.

Thông báo minh họa sau khi hệ thống thực sự xác nhận và sửa lỗi.

Em rất muốn Lingora có khả năng thừa nhận và sửa sai như thế này.

Người dùng không cần một AI luôn tuyên bố mình đúng. Họ cần một hệ thống đáng tin cậy, có trách nhiệm với những gì mình dạy.

## **9. Thứ tự ưu tiên triển khai**

| Ưu tiên | Công việc                                        |
| ------- | ------------------------------------------------ |
| P0      | Gỡ hai bài sửa câu sai đã xác nhận               |
| P0      | Rà soát các bài tập ngữ pháp dễ có nhiều đáp án  |
| P0      | Cơ chế báo lỗi và vô hiệu hóa kết quả sai đề     |
| P0      | Chú thích kiến thức hỗ trợ theo kỹ năng mục tiêu |
| P1      | Forecast Snapshot                                |
| P1      | Thông báo thay đổi lộ trình có căn cứ            |
| P1      | Content Quality Gate                             |
| P2      | Biểu đồ lịch sử dự báo                           |
| P2      | Cải thiện hoạt động lấp đầy Quick                |

## **11. Đánh giá chung**

Em thấy hai tính năng mới đáng đầu tư nhất là:

**Living Roadmap:** giúp người dùng thấy nỗ lực hôm nay thay đổi tương lai như thế nào.

**Self-correcting Learning System:** giúp hệ thống phát hiện, tiếp nhận và sửa lỗi của chính mình mà không làm tổn hại hồ sơ năng lực người học.

Đây cũng là hai năng lực có thể tạo khác biệt cho Lingora khi thương mại hóa.

Đánh giá lần này dựa trên báo cáo của Codex. Em chưa trực tiếp rà 16 bài tập, mã nguồn FSRS hay dữ liệu dự báo, nên cần kiểm chứng các cơ chế hoàn tác trước khi áp dụng vào dữ liệu thật.

**Em muốn Lingora càng được sử dụng thì càng hiểu người học, đồng thời chất lượng kiến thức và bài tập của chính hệ thống cũng ngày càng tốt hơn.**