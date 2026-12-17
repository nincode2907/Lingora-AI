nhanaj xét, ý kiến của sếp:

- câu nhập chữ nhiều cái chưa tự focus, phải click chuột vào rồi gõ (nếu tab thì rất lâu)
- coach chưa thông minh hoặc ngữ cảnh chưa đầy đủ lắm (cần check rồi cải tiến lại)
- 2 từ phương trùng nhau (hỏi vậy ta biết từ nào)
- rồi từ vựng mới nhưng lại là kanji (ví dụ như Đông - tính là từ vựng)
- lộ trình sớm 1 ngày nhưng báo cáo là 14/9 so với ban đầu là 30/9 mặc dầu tôi nhớ là cần 2 tuần gì đó(cần check lại)
- về nhiều từ đã học rồi như 一日、とし、二つ ,.. thì lại tính là từ mới và học lại k rõ rsfs mặc dù thuật toán này thì cũng reset lại 10p à, check lại (nhưng cũng k phải nhãn từ mới chứ)
- progress để là ../49 nhưng xong 49 tự động nhảy lên số lớn hơn ko rõ lý do (mặc dù có thẻ các thẻ mới đến hạn) nhưng rất bức xúc
- rồi ở ngoài ghi 1 thẻ đến hạn vào bên trong là 30 thẻ

RỒi em nhận xét tiếp
Sếp, em đã giải nén `report1612.rar` và đối chiếu các ảnh chụp ngày 16/12 với những vấn đề sếp vừa nêu.

Lần này em thấy Lingora đang gặp một vấn đề lớn hơn chất lượng bài giảng: **tính nhất quán của toàn bộ trải nghiệm học tập**.

Người dùng đã tin tưởng app để giao việc quản lý kiến thức, lịch ôn và lộ trình. Nhưng nếu học rồi vẫn bị gọi là kiến thức mới, hoàn thành 49 câu lại xuất hiện thêm 20 câu, hoặc Coach không giải thích được số liệu của chính hệ thống, niềm tin đó sẽ giảm rất nhanh.

Em muốn ưu tiên sửa những vấn đề này trước khi phát triển thêm tính năng.

## **1. Tổng hợp các vấn đề**

| Vấn đề                           | Mức ưu tiên | Nhận xét                             |
| -------------------------------- | ----------- | ------------------------------------ |
| Không tự focus ô nhập            | P1          | Gây gián đoạn liên tục               |
| Coach thiếu ngữ cảnh             | P0          | Chưa khai thác đủ dữ liệu hệ thống   |
| Hai từ 方 không phân biệt         | P0          | Câu hỏi thiếu thông tin              |
| Kanji và từ vựng trùng hình thức | P1          | Cần phân biệt mục tiêu học           |
| Ngày dự báo 14/9 và 30/9         | P0          | Số liệu không nhất quán              |
| Từ đã học bị gọi là từ mới       | P0          | Cần kiểm vòng đời kiến thức và thẻ   |
| Tiến độ 49 nhảy lên 69           | P0          | Vi phạm kỳ vọng của người học        |
| Ngoài báo 1 thẻ, vào trong 30    | P0          | Số lượng và CTA không tương ứng      |
| Câu điền từ chấp nhận あうます       | P0          | Lỗi ngữ pháp em phát hiện thêm       |
| Mục tiêu bài học quá dài         | P1          | Vẫn mang tính báo cáo hơn giáo trình |

P0 ở đây là những vấn đề nên giải quyết trước khi tiếp tục mở rộng chức năng.

## **2. Ô nhập chữ không tự focus**

Em đồng ý hoàn toàn với sếp. Một ứng dụng học bằng bàn phím mà mỗi lần chuyển câu phải sử dụng chuột sẽ rất khó chịu, đặc biệt trong buổi ôn hàng chục câu.

Trong các ảnh 22:01:30, 22:36:10 và 22:43:09 đều có dạng câu cần nhập đáp án.

Em muốn Lingora hỗ trợ trải nghiệm học hoàn toàn bằng bàn phím trên desktop:

| Thao tác                 | Hành vi                                  |
| ------------------------ | ---------------------------------------- |
| Chuyển sang câu nhập chữ | Tự focus ô đáp án                        |
| Enter khi đang nhập      | Kiểm tra đáp án                          |
| Enter sau khi đã chấm    | Sang câu tiếp theo                       |
| Space                    | Lật flashcard                            |
| Phím 1–4                 | Chọn đáp án hoặc mức FSRS tùy trạng thái |
| H                        | Hiện gợi ý                               |
| Escape                   | Đóng hộp thoại đang mở                   |

Đặc biệt phải xử lý **Japanese IME**. Khi người dùng đang chuyển kana thành Kanji và bấm Enter để xác nhận chữ, app không được hiểu nhầm thành nộp bài.

Về kỹ thuật, cần kiểm tra `isComposing`, trạng thái câu hỏi và focus của hộp thoại Coach. Không được tự giành focus khi người dùng đang chat hoặc AI vừa cập nhật dữ liệu nền.

Trên điện thoại, không nhất thiết tự bật bàn phím khi vào mọi câu, vì có thể làm giao diện bị che.

## **3. Hai từ 方 — lỗi thiết kế câu hỏi rất rõ**

Trong ảnh giáo trình ngày 16/12, Lingora có hai mục từ vựng:

## **方**

## **かた**

Người, vị

**あの方**

Vị kia, người kia.

## **方**

## **ほう**

Hướng, phía

**東の方**

Về phía đông.

Nhưng trong ảnh lúc 22:29:08, câu hỏi chỉ hiển thị:

ĐỌC ĐƯỢC · N5

## **方**

Từ này đọc thế nào?

かた?

ほう?

Không đủ thông tin để xác định đáp án duy nhất.

Sếp phản ánh đúng. Không thể yêu cầu người học đoán xem database đang chọn ID của từ nào.

### **Cách sửa em đề xuất**

DEMO · KIỂM TRA CÁCH ĐỌC THEO NGỮ CẢNH

Người, vịHướng, phía

# **あの方は先生です。**

Vị kia là giáo viên.

**Chữ 方 trong câu này đọc thế nào?**

かたほう



Không chỉ sửa riêng 方. Cần có luật chung cho những từ cùng cách viết nhưng khác cách đọc hoặc nghĩa.

Code hoàn toàn có thể phát hiện các mục có cùng `surface_form` nhưng khác `reading` hoặc `sense_id`, sau đó bắt buộc bổ sung nghĩa hoặc ngữ cảnh khi tạo câu kiểm tra.

Không cần gọi AI mỗi lần làm bài.

## **4. Từ vựng và Kanji — cần phân biệt bản chất kiến thức**

Trong giáo trình hôm nay, em thấy các mục:

| Từ vựng | Cách đọc | Nghĩa       |
| ------- | -------- | ----------- |
| 中       | なか       | Bên trong   |
| 前       | まえ       | Phía trước  |
| 東       | ひがし      | Phía đông   |
| 方       | かた       | Người, vị   |
| 方       | ほう       | Hướng, phía |

Về mặt tiếng Nhật, **東 vừa là một chữ Kanji, vừa có thể là một từ vựng độc lập khi đọc là ひがし**. Vì vậy, việc xếp 東 vào từ vựng không nhất thiết là sai.

Tuy nhiên, cách Lingora tổ chức bài học hiện tại khiến hai loại kiến thức này khó phân biệt.

HỌC TỪ VỰNG

## **東**

**ひがし**\
Phía đông.

東へ行きます。

Đi về phía đông.

**Mục tiêu**

Hiểu nghĩa và đọc được từ ひがし trong câu.

HỌC KANJI

## **東**

**ĐÔNG**

On: トウ · Kun: ひがし

東京（とうきょう）

東西（とうざい）

**Mục tiêu**

Nhận diện chữ và hiểu cách đọc trong các từ khác nhau.

Hai hoạt động có mục tiêu khác nhau, nhưng có thể dùng chung phần giới thiệu và một số bằng chứng phù hợp.

### **Em phát hiện thêm hai vấn đề**

**Thứ nhất, âm Hán Việt của 東 đang sai.**

Trong ảnh 22:06:50 và 22:08:33, app hiển thị âm Hán Việt là “ĐANG”, sau đó còn có cảnh báo rằng âm “đang” không thể hiện nghĩa phía đông.

Âm Hán Việt đúng của 東 là **ĐÔNG**.

Đây là lỗi dữ liệu, không phải vấn đề cần giải thích bằng AI. Nên sửa tại nguồn và rà lại những âm Hán Việt do AI bổ sung.

**Thứ hai, Lingora đang dạy từ 中 và chữ Hán 中 trong cùng ngày.**

Trong ảnh lúc 22:34:07, khi học Kanji 中, app đã nhận ra sếp vừa học từ 中（なか） và đánh dấu “Sếp đã học”.

Đây là cơ chế kết nối tốt. Nhưng em muốn tiến thêm một bước: nếu học hai mục có cùng chữ trong một ngày, hãy giảng chúng cùng nhau để tránh lặp nội dung không cần thiết.

CONCEPT · HỌC TỪ VỰNG VÀ KANJI KẾT HỢP

## **中**

**TRUNG**\
Trong, giữa.

なか · チュウ

**Từ vựng hôm nay**

中（なか）— Bên trong.

箱の中 — Bên trong hộp.

**Mở rộng cách đọc Kanji**

中学校（ちゅうがっこう）— Trường trung học cơ sở.

Một phần giới thiệu, hai mục tiêu học tập riêng.

Không cần gộp ID từ vựng và Kanji trong database. Chỉ cần Daily Classroom nhận biết chúng có nội dung giao nhau và tổ chức cách dạy hiệu quả hơn.

## **5. Từ đã học rồi lại được đánh dấu là từ mới — cần audit FSRS**

Đây là vấn đề em muốn Codex kiểm tra kỹ nhất ở Learning Core.

Trong ảnh 22:41:31, thẻ đang hỏi:

> Mùng một; ngày đầu tháng.

Đây là từ 一日（ついたち） mà sếp đã học từ những ngày đầu. Tuy nhiên, thẻ vẫn mang nhãn **Mới**.

Ngoài ra, sếp còn phản ánh とし và 二つ cũng xuất hiện tương tự.

Em nghĩ cần phân biệt ba cấp độ dữ liệu.

# **一日**

**Kiến thức**

Người học đã tiếp cận từ này.

**Hiểu nghĩa**

Đã học

**Cách đọc**

Đã học

**Nhìn nghĩa nhớ từ**

Có thể là thẻ mới

Minh họa giả thuyết về cách hệ thống phân chia kỹ năng; chưa xác minh database.

Có thể 一日 đã được học ở kỹ năng nhận diện nghĩa và cách đọc, nhưng thẻ nhìn nghĩa nhớ từ mới được tạo hoặc học lần đầu.

Nếu đúng như vậy, **FSRS có thể không sai, nhưng nhãn giao diện đang sai về ý nghĩa đối với người học**.

### **Cần phân biệt bốn tình huống**

| Tình huống                            | Nhãn nên hiển thị |
| ------------------------------------- | ----------------- |
| Chưa từng tiếp cận kiến thức          | Kiến thức mới     |
| Đã học từ, lần đầu luyện kỹ năng khác | Luyện kỹ năng mới |
| Đã học, đến hạn ôn                    | Ôn tập            |
| Đã học nhưng quên                     | Củng cố lại       |
| Chưa đến hạn nhưng được chọn ôn       | Ôn sớm            |

Không nên gọi tất cả thẻ có trạng thái FSRS mới là “Kiến thức mới”.

### **5.1. Tại sao lại có lịch 10 phút?**

Trong ảnh 22:28:51 với 前 và 22:40:56 với 上げる, app hiển thị:

Quên

**1 phút**

Khó

**5 phút**

Được

**10 phút**

Dễ

**15 ngày**

Đây có thể là lịch học ngắn hạn hoặc học lại được cấu hình trong scheduler. Khoảng cách 10 phút tự nó không chứng minh FSRS bị reset.

Nhưng nếu thẻ đã được đánh giá nhiều lần, đang có trạng thái ghi nhớ dài hạn, sau đó lại quay về trạng thái mới mà không có lý do rõ ràng thì cần điều tra.

Em yêu cầu Codex truy vết cụ thể các mục:

- 一日（ついたち）
- とし
- 二つ（ふたつ）
- 前（まえ）
- 上げる（あげる）

Đối chiếu `knowledge_id`, `card_id`, kỹ năng, thời điểm tạo thẻ, lịch sử trả lời, trạng thái trước và sau mỗi lần ôn, stability, difficulty, due date và nguyên nhân được chọn vào buổi học.

Cần kiểm tra xem migration hoặc thay đổi cách phân chia kỹ năng gần đây có tạo thẻ trùng hoặc làm mất liên kết với lịch sử trước đó không.

**Không được giải quyết bằng cách reset toàn bộ FSRS hoặc đánh dấu tất cả thẻ cũ là đã thuộc.**

## **6. Tiến độ 49 câu tự nhảy lên 69 — cần sửa ngay**

Em đã thấy rõ vấn đề này trong chuỗi ảnh.

DIỄN BIẾN BUỔI HỌC THỰC TẾ

22:36

**19/49**

22:39

**50/69**

22:41

**63/69**

**20 câu được bổ sung vào tổng số đang hiển thị.**

Đặt mình vào vị trí người học: sếp đã cố gắng hoàn thành gần 49 câu, chuẩn bị được nghỉ, nhưng hệ thống tự động kéo dài buổi học.

Về thuật toán, việc bổ sung thẻ có thể có lý do. Về trải nghiệm, đây là một hành vi rất không tốt.

### **Nguyên tắc em muốn chốt: Session Contract**

Khi người dùng bắt đầu một buổi học, app phải thiết lập phạm vi buổi đó.

Nếu ban đầu có 49 câu thì mặc định hoàn thành 49 câu sẽ kết thúc buổi học. Không tự động tăng mẫu số vì phát sinh thẻ mới đến hạn.

Các thẻ phát sinh vẫn được lưu và xử lý đúng lịch. Chỉ không được tự động nối vô hạn vào buổi hiện tại.

# **Hoàn thành buổi học!**

49/49 câu theo kế hoạch

Trong lúc học, có thêm 20 thẻ cần xử lý.\
Sếp có thể nghỉ hoặc tiếp tục nếu còn thời gian.

Ôn thêm 20 thẻKết thúc buổi học

Concept minh họa cách xử lý 20 thẻ phát sinh; chưa xác định 20 thẻ thực tế thuộc loại nào.

Đối với các câu sai cần sửa ngay, app vẫn có thể xen một lượt củng cố ngắn, nhưng phải có giới hạn rõ ràng và không tạo một buổi học không có điểm kết thúc.

## **7. Bên ngoài báo 1 thẻ, vào bên trong lại có 30 thẻ**

Hai ảnh 22:43:05 và 22:43:09 xác nhận điều sếp phản ánh.

MÀN HÔM NAY

## **1**

Thẻ đến hạn

Bắt đầu học · 5 phút

SAU KHI BẮT ĐẦU

## **1/30**

Lingora Quick

30 câu trong hàng đợi

Theo cơ chế Quick được Codex giải thích trước đây, hệ thống có thể lấy thêm thẻ chưa đến hạn để lấp đủ thời gian.

Vậy nên đây chưa chắc là lỗi truy vấn số thẻ đến hạn. Nhưng là lỗi về **kỳ vọng của người dùng**.

Em đề xuất phân biệt rõ ba chế độ:

| Chế độ          | Nội dung                   | Điều kiện kết thúc                |
| --------------- | -------------------------- | --------------------------------- |
| Ôn đến hạn      | Chỉ thẻ đến hạn            | Hết thẻ đã chọn                   |
| Bài học hôm nay | Giáo trình, ôn và luyện    | Hết kế hoạch buổi học             |
| Quick 5 phút    | Lựa chọn hoạt động phù hợp | Đủ thời gian hoặc người dùng dừng |

Màn Hôm nay trong trường hợp này nên hiển thị:

**Lingora Coach**

## **Sếp chỉ còn một thẻ đến hạn.**

Có thể ôn nốt thẻ này hoặc dành thêm vài phút củng cố kiến thức.

Ôn 1 thẻ đến hạn

**Học thêm 5 phút**

Gồm các hoạt động củng cố được đề xuất.

Không lấy Quick làm lựa chọn duy nhất khi người dùng chỉ muốn xử lý những thẻ đến hạn.

Ngoài ra, ở chế độ Quick, em nghĩ **thời gian nên là chỉ số chính**, không phải số lượng câu 1/30. Vì 30 câu có thể kéo dài hơn 5 phút rất nhiều nếu gồm cả phần giảng bài và nhập chữ.

## **8. Lộ trình sớm một ngày nhưng ngày dự báo khác nhau**

Đây là lỗi nhất quán dữ liệu rất rõ trong bộ ảnh.

ĐỐI CHIẾU CÁC MÀN HÌNH NGÀY 16/12/2026

Thông báo Knowledge Radar

# **14/09/2031**

Lộ trình sớm hơn 1 ngày

Coach · Dự kiến học hết lần đầu

# **16/09/2031**

Chiến lược, Mô phỏng và Coach · Hoàn thành cả củng cố

# **30/09/2031**

Khoảng cách giữa 14/9 và 30/9 là 16 ngày.

Em nghi ngờ thông báo Radar và bộ dự báo chính đang sử dụng các mốc khác nhau, hoặc thông báo Radar đang giữ snapshot cũ.

Đặc biệt, trong Chat, Coach còn hiển thị rõ:

- Học hết lần đầu: 16/09/2031.
- Hoàn thành phạm vi học và củng cố: 30/09/2031.

Hai mốc này cách nhau đúng 14 ngày, phù hợp với khoảng đệm mà Lingora đã thiết kế trước đây.

Nhưng ngày 14/09/2031 của Radar chưa được giải thích.

### **Cần thống nhất một nguồn dự báo**

**Forecast Snapshot**

ID · Phiên bản · Ngày tính · Giả địnhNgày học hết · Ngày hoàn thành củng cố

**Hôm nay**

Cùng nguồn dữ liệu

**Lộ trình**

Cùng nguồn dữ liệu

**Knowledge Radar**

Cùng nguồn dữ liệu

**Coach Chat**

Cùng nguồn dữ liệu

Nếu Radar thông báo sớm một ngày thì phải ghi rõ mốc trước đó và mốc mới của **cùng một loại dự báo**, với cùng mục tiêu và giả định có thể so sánh.

Không dùng ngày học hết để so với ngày hoàn thành cả củng cố.

### **Một vấn đề lớn hơn**

Lộ trình ngày 12/12 từng dự báo hoàn thành vào 08/03/2029. Hiện ngày 16/12 lại dự báo 30/09/2031.

Đây là thay đổi rất lớn.

Có thể nguyên nhân là hệ thống đã tính thêm thời gian giảng bài, cá nhân hóa tốc độ học hoặc sửa bộ mô phỏng. Nhưng app phải có khả năng giải thích nguyên nhân, thay vì chỉ âm thầm thay đổi ngày.

Em đề nghị Codex đối chiếu Forecast Snapshot và phiên bản thuật toán. Nếu không còn dữ liệu cũ để dựng lại thì nói rõ, không suy đoán nguyên nhân.

## **9. Coach chưa đủ thông minh — em thấy rõ vấn đề qua đoạn Chat**

Đây là phần em muốn đầu tư cải tiến đáng kể.

Trong bộ ảnh, khi sếp hỏi về sự khác biệt giữa ngày dự báo và thông báo Radar, Coach trả lời rằng chưa đủ dữ liệu, sau đó yêu cầu sếp cho xem mốc ngày mà thông báo “sớm hơn một ngày” đang so sánh.

**Trong khi chính Lingora đã tạo ra thông báo đó.**

Coach không nên yêu cầu người dùng cung cấp lại dữ liệu nội bộ mà hệ thống có thể truy xuất.

### **9.1. Đánh giá từng cuộc trao đổi**

| Câu hỏi của sếp                        | Vấn đề của Coach                                              |
| -------------------------------------- | ------------------------------------------------------------- |
| Theo kế hoạch bao lâu đạt mục tiêu?    | Không viết được phân tích, chuyển sang thẻ số liệu            |
| Tại sao báo sớm một ngày, nay là 14/9? | Không truy xuất được dữ liệu thông báo Radar                  |
| Hôm nay học gì?                        | Trộn giữa đã học, kế hoạch và phần còn lại                    |
| Sao không thấy ngữ pháp và Kanji?      | Không giải thích được cơ chế chọn hoạt động                   |
| 東 này là Kanji mà?                     | Phân biệt được từ và chữ nhưng không xác nhận lịch sử học chữ |
| Kiến thức này đã học chưa?             | Chưa khai thác đầy đủ bằng chứng theo kỹ năng                 |

Em đánh giá đây chủ yếu là vấn đề **context, tool và cách điều phối truy vấn**, chưa đủ căn cứ kết luận model Sol Medium yếu.

Trong lần hỏi đầu tiên, giao diện còn ghi rõ lời do app soạn từ số liệu, không qua AI. Như vậy ít nhất một phần câu trả lời là fallback.

Cần kiểm tra vì sao AI không trả lời thành công trước khi quyết định đổi model.

### **9.2. Coach cần có khả năng kiểm tra chính hệ thống Lingora**

Hiện Coach có 15 công cụ theo thiết kế trước đây. Em muốn rà lại chúng theo những câu hỏi thực tế mà sếp vừa đặt.

| Năng lực cần có                 | Công cụ hoặc khả năng đề xuất |
| ------------------------------- | ----------------------------- |
| Biết vì sao một câu xuất hiện   | `explain_card_selection`      |
| Biết từ đã học khi nào          | `get_item_learning_history`   |
| Phân biệt từ mới và kỹ năng mới | `get_item_skill_states`       |
| Biết vì sao số câu tăng         | `get_session_queue_changes`   |
| Giải thích số thẻ đến hạn       | `get_review_queue_summary`    |
| So sánh hai dự báo              | `compare_forecast_snapshots`  |
| Đọc thông báo Radar             | `get_recent_radar_events`     |
| Biết đã học gì và còn gì        | `get_daily_learning_summary`  |
| Biết chiến lược hiện hành       | `get_active_strategy`         |

Không nhất thiết tạo chín công cụ mới. Trước tiên hãy kiểm tra 15 công cụ hiện tại và mở rộng kết quả trả về nếu đã có chức năng tương đương.

### **9.3. Nâng cấp Context Builder**

**Learner Memory**

Kiến thức và điểm yếu

**Session Context**

Buổi học đang thực hiện

**Forecast Context**

Dự báo và thay đổi

**Recent Events**

Radar, lỗi và tiến bộ

**Screen Context**

Màn hình đang xem

**Teaching Context**

Unit và bài học hôm nay

**Context Builder**

Chọn đúng dữ liệu cho câu hỏi hiện tại

## **Lingora Coach**

Truy vấn → Đối chiếu → Phân tích → Giải thích

Không nhồi toàn bộ lịch sử vào prompt. Hệ thống nên cung cấp một lượng ngữ cảnh cơ bản, sau đó Coach truy vấn thêm theo mục đích của câu hỏi.

Hai vòng công cụ hiện tại có thể đủ cho câu hỏi đơn giản. Nhưng với yêu cầu đối chiếu FSRS hoặc dự báo, cần cho phép đọc thêm dữ liệu trong giới hạn kiểm soát, hoặc cung cấp công cụ tổng hợp phù hợp hơn.

### **9.4. Coach cần biết thừa nhận dữ liệu mâu thuẫn**

Ví dụ, khi sếp hỏi vì sao báo 14/9 nhưng dự báo là 30/9, em muốn Coach phản hồi theo hướng:

**Lingora Coach**

Sếp đang thấy hai mốc dự báo khác nhau.

| Nguồn                 | Ngày       |
| --------------------- | ---------- |
| Thông báo Radar       | 14/09/2031 |
| Học hết lần đầu       | 16/09/2031 |
| Hoàn thành cả củng cố | 30/09/2031 |

Ngày hoàn thành củng cố muộn hơn ngày học hết 14 ngày. Tuy nhiên, thông báo Radar chưa có đủ dữ liệu để xác định đang so sánh mốc nào.

Em chưa thể khẳng định lộ trình thực sự sớm hơn một ngày từ các số liệu này.

Minh họa lời đáp có căn cứ, sử dụng số liệu xuất hiện trong ảnh.

Đây là một câu trả lời thông minh hơn, dù chưa tìm được nguyên nhân gốc.

Coach không cần lúc nào cũng có đáp án. Nhưng cần biết chính xác hệ thống biết gì, chưa biết gì và có thể kiểm tra thêm điều gì.

## **10. Những lỗi khác em phát hiện trong báo cáo**

### **10.1. Lỗi chia động từ trong câu điền từ**

Trong hai ảnh 22:01:30 và 22:02:25, câu hỏi là:

**友だちに＿＿ます。**

Sếp nhập `あう` và hệ thống chấm đúng.

Kết quả hiển thị thành:

# **友だちにあうます。**

Sai cách chia động từ.

# **友だちにあいます。**

Tôi gặp bạn.

**Quy tắc**

会う → 会います

あう → あいます

Lỗi này nghiêm trọng vì app đang dạy người học một dạng động từ sai.

Có khả năng bài tập lấy dạng từ điển làm đáp án, trong khi câu hỏi lại yêu cầu dạng thân động từ đứng trước ます.

Cần kiểm tất cả bài điền từ có sử dụng dạng chia động từ.

Nếu mục tiêu kiểm tra từ vựng, hãy để người dùng điền một dạng từ phù hợp với câu. Nếu kiểm tra cách chia, phải ghi bằng chứng đúng kỹ năng chia thể.

### **10.2. Mục tiêu giáo trình hôm nay lại quá nhiều chữ**

Trong ảnh Today lúc 22:26:50, phần mục tiêu gồm hai đoạn dài giải thích 前, 後ろ, 中, 方 và cả cách đọc của 行く.

Nội dung có ích, nhưng không phải tất cả đều nên xuất hiện ngay khi mở app.

Em muốn mục tiêu hôm nay chỉ còn:

MỤC TIÊU HÔM NAY

**Diễn đạt vị trí, phương hướng và phương tiện di chuyển.**

# **バスで駅へ行きます。**

Đi đến nhà ga bằng xe buýt.

6 từ vựng · 3 Kanji · 1 mẫu ngữ pháp

Chi tiết về hai cách đọc 方 nên nằm trong bài giảng tương ứng. Không cần bắt người dùng đọc hết phần giải thích trước khi bắt đầu.

### **10.3. Phần luyện có hướng dẫn đang làm khá tốt**

Trong ảnh 22:31:51, Lingora đã kết nối:

- ～と: người đi cùng.
- ～で: phương tiện.
- 時々: tần suất.

Thông qua câu:

**時々、家族とバスで帰ります。**

Thỉnh thoảng tôi về cùng gia đình bằng xe buýt.

Sau đó app chuyển sang luyện độc lập, đồng thời ghi rõ phần luyện có hướng dẫn không tính vào lịch ôn.

Đây là cải tiến đúng hướng. Em muốn giữ lại.

### **10.4. Bài giảng Kanji đã tốt hơn**

Trong bài 出, Lingora kết nối được 出る, 出す và 出かける.

Trong bài 中, hệ thống đã ưu tiên từ 中（なか） vừa được học, rồi mở rộng sang những từ có cách đọc khác.

Đây là cách giảng Kanji tốt hơn rất nhiều so với chỉ hiển thị âm On, âm Kun và một danh sách nghĩa.

Cần tiếp tục nâng chất lượng dữ liệu, không cần thiết kế lại component.

## **11. Tiến bộ sau một tuần**

Mặc dù còn nhiều lỗi, em vẫn thấy hệ thống đã ghi nhận được một số thành quả tích cực.

LINGORA GROWTH · 7 NGÀY ĐẦU

Kiến thức ghi nhớ ổn định

## **14**

Thời gian học

## **117 phút**

Ngày có học

# **6/7**

Radar trả lời đúng

# **15/18**

**Kiến thức ghi nhớ ổn định**

Từ vựng

**8**

Kanji

**4**

Ngữ pháp

**2**

Số liệu theo giao diện trong báo cáo, không phải kết quả kiểm tra database.

So với ngày 14/12, số kiến thức được hệ thống xác nhận ghi nhớ ổn định đã tăng từ 4 lên 14.

Màn Kanji cũng không còn kẹt ở 0/20:

| Kỹ năng  | Dữ liệu ngày 16/12   |
| -------- | -------------------- |
| Từ vựng  | 88%                  |
| Cách đọc | 84%                  |
| Ghi nhớ  | 93%                  |
| Kanji    | 7/20 câu kiểm chứng  |
| Ngữ pháp | 16/20 câu kiểm chứng |
| Đọc hiểu | 2/20 câu kiểm chứng  |

Đây là tín hiệu hệ thống bắt đầu thu được nhiều bằng chứng khách quan hơn.

Tuy nhiên, với những nghi vấn về FSRS và câu hỏi sai đề vừa phát hiện, cần kiểm tra độ tin cậy của những chỉ số này trước khi dùng chúng để đánh giá năng lực thực sự.

## **12. Em đề xuất một đợt riêng: Learning Reliability**

Tạm thời chưa mở rộng thêm chức năng lớn. Tập trung vào độ tin cậy của hệ thống.

| Nhóm công việc                               | Ưu tiên |
| -------------------------------------------- | ------- |
| Session Contract — không tự kéo dài buổi học | P0      |
| Đồng nhất số thẻ ngoài và trong buổi học     | P0      |
| Audit vòng đời thẻ FSRS                      | P0      |
| Phân biệt kiến thức mới và kỹ năng mới       | P0      |
| Xử lý từ đồng hình khác cách đọc             | P0      |
| Sửa câu điền từ sai dạng chia                | P0      |
| Đồng nhất Forecast Snapshot                  | P0      |
| Audit Coach context, tools và fallback       | P0      |
| Kiểm tra chất lượng âm Hán Việt              | P1      |
| Auto focus và keyboard navigation            | P1      |
| Kết hợp giảng từ và Kanji trùng chữ          | P1      |
| Rút gọn mục tiêu Today                       | P1      |

## **14. Nhận định chung về Lingora**

Em nghĩ hiện nay Lingora đã có đủ nhiều chức năng. Điểm yếu bắt đầu chuyển sang sự phối hợp giữa các chức năng.

Kiến trúc học tập

**8.5/10**

Cá nhân hóa lộ trình

**8/10**

Chất lượng bài giảng

**7.5/10**

Theo dõi tiến bộ

**8/10**

Độ tin cậy của bài tập

**6/10**

Tính nhất quán dữ liệu

**5.5/10**

Trải nghiệm buổi học

**6/10**

Trí thông minh của Coach

**6/10**

Đánh giá chủ quan qua các ảnh chụp và quá trình phát triển, không phải benchmark chuyên môn.

Đánh giá lần này dựa trên bộ ảnh và PDF trong `report1612.rar`. Em chưa truy cập mã nguồn, database hoặc log của codex-server, nên các giả thuyết về trạng thái FSRS, nguyên nhân hàng đợi tăng và snapshot dự báo cần Codex kiểm chứng.

Nếu là em, em sẽ tạm dừng phát triển tính năng mới để thực hiện một vòng **Reliability Audit**.

Lingora phải bảo đảm năm điều cơ bản:

- Đã học thì hệ thống phải nhớ.
- Đã trả lời đúng thì phải được đánh giá công bằng.
- Đã cam kết số câu thì phải có điểm kết thúc.
- Đã đưa ra con số thì phải giải thích được.
- Coach phải hiểu dữ liệu của chính ứng dụng mình.

**Sự thông minh của Lingora không chỉ nằm ở việc AI tạo được bài giảng hay, mà còn ở việc người dùng có thể yên tâm giao toàn bộ quá trình học của mình cho hệ thống.**
Đúng sếp, em cũng thấy phần Mô phỏng hiện tại có hai vấn đề lớn:

- **Kết quả tính toán chưa đủ sức thuyết phục.** Tăng thời gian học từ 20 lên 30 phút, tức tăng 50%, nhưng thời gian hoàn thành lộ trình lại giảm gần một nửa. Điều này có thể xảy ra do chi phí ôn tập, nhưng hệ thống chưa chứng minh được nguyên nhân.
- **Phần “Sức mạnh của thêm một từ” chưa tạo được động lực.** Người dùng muốn thấy lợi ích của việc cố gắng thêm một chút mỗi ngày, nhưng app lại thông báo học thêm từ thì phải bớt Kanji và ngữ pháp. Nghe giống một bài toán phân bổ tài nguyên hơn là một tính năng truyền cảm hứng.

Em muốn xem lại cả mô hình tính toán lẫn cách truyền đạt kết quả, không chỉ sửa câu chữ.

## **1. Phân tích số liệu mô phỏng hiện tại**

Tổng hợp từ các ảnh sếp gửi:

| Chỉ số               | 20 phút    | 30 phút    | 45 phút    | 60 phút    | 90 phút    |
| -------------------- | ---------- | ---------- | ---------- | ---------- | ---------- |
| Từ vựng sau 1 năm    | 1.381      | 2.101      | 3.459      | 4.751      | 4.800      |
| Kanji                | 310        | 647        | 988        | 1.357      | 1.625      |
| Ngữ pháp             | 141        | 324        | 392        | 392        | 392        |
| Tổng kiến thức       | 1.832      | 3.072      | 4.839      | 6.500      | 6.817      |
| Dự kiến hoàn thành   | 13/05/2031 | 01/07/2029 | 19/07/2028 | 26/02/2028 | 10/12/2027 |
| Chậm so với mục tiêu | 1.254 ngày | 573 ngày   | 226 ngày   | 82 ngày    | 4 ngày     |

**Thời gian dự kiến để hoàn thành lộ trình**

Tính từ ngày 16/12/2026

**20 phút/ngày**

13/05/2031

1.609 ngày

**30 phút/ngày**

01/07/2029

928 ngày

**45 phút/ngày**

19/07/2028

581 ngày

**60 phút/ngày**

26/02/2028

437 ngày

**90 phút/ngày**

10/12/2027

359 ngày

Khi tăng từ 20 lên 30 phút/ngày:

Thời gian học mỗi ngày

# **+50%**

Tổng kiến thức sau một năm

# **+67,7%**

Thời gian hoàn thành giảm

# **42,3%**

Ngày được rút ngắn

# **681 ngày**

Tức là học thêm 10 phút mỗi ngày, dự báo hoàn thành sớm hơn khoảng 1 năm 10 tháng.

**Chưa thể kết luận phép tính sai, nhưng đây là mức chênh lệch đủ lớn để yêu cầu audit thuật toán.**

## **2. Vì sao tăng 50% thời gian lại có thể giảm hơn 40% thời gian hoàn thành?**

Có một cơ chế có thể giải thích hiện tượng này: **thời gian ôn tập chiếm phần lớn ngân sách của người học ở nhịp thấp**.

Giả sử mỗi ngày sếp cần 12 phút ôn kiến thức cũ.

**Mô phỏng phân bổ thời gian**

# **20 phút/ngày**

15'

30'

60'

90'

12'

8'

● Ôn kiến thức cũ● Tiếp thu kiến thức mới

Ngân sách học mới

# **8 phút**

So với nhịp 20 phút

# **1.00 lần**

Minh họa với giả định cố định 12 phút ôn tập. Không phải kết quả FSRS thật; tải ôn thực tế sẽ thay đổi khi học thêm kiến thức.

Ví dụ:

| Hoạt động         | 20 phút/ngày | 30 phút/ngày |
| ----------------- | ------------ | ------------ |
| Ôn kiến thức cũ   | 12 phút      | 12 phút      |
| Học kiến thức mới | 8 phút       | 18 phút      |
| Ngân sách học mới | 100%         | 225%         |

Như vậy, tăng 50% tổng thời gian có thể làm tăng 125% thời gian dành cho kiến thức mới.

Nếu đây thực sự là nguyên nhân khiến dự báo của Lingora thay đổi mạnh, app nên giải thích bằng cách này. Người dùng sẽ hiểu được lý do thay vì chỉ nhìn thấy một ngày hoàn thành xa tít.

Tuy nhiên, khi học nhiều kiến thức mới hơn thì tải ôn về sau cũng tăng. Do đó, không thể giả định 12 phút ôn cố định trong suốt nhiều năm.

## **3. Những điểm em nghi ngờ trong thuật toán hiện tại**

### **3.1. Tỷ lệ phân bổ kiến thức thay đổi bất thường**

**Cơ cấu kiến thức tiếp cận sau một năm**

**20 phút/ngày**

1.832 mục

75%

17%

**30 phút/ngày**

3.072 mục

68%

21%

**45 phút/ngày**

4.839 mục

71%

20%

**60 phút/ngày**

6.500 mục

73%

21%

**90 phút/ngày**

6.817 mục

70%

24%

● Từ vựng● Kanji● Ngữ pháp

Tăng từ 20 lên 30 phút:

- Từ vựng tăng 52%.
- Kanji tăng 109%.
- Ngữ pháp tăng 130%.

Tại sao chỉ thêm 10 phút mà số mẫu ngữ pháp sau một năm tăng hơn gấp đôi?

Có thể bộ lập kế hoạch sử dụng cách chia suất học theo số nguyên, khiến một số ngưỡng thời gian mở thêm suất Kanji và ngữ pháp. Cũng có thể do cách phân bổ thời gian ôn giữa các kỹ năng.

Cần Codex kiểm tra xem đây là chủ ý sư phạm hay hiệu ứng phụ của thuật toán.

### **3.2. Chạm giới hạn kho kiến thức**

Ở nhịp 45 phút, ngữ pháp đã đạt 392 mẫu. Tăng lên 60 hoặc 90 phút vẫn giữ nguyên 392 mẫu.

Tương tự, từ vựng ở nhịp 60 phút là 4.751, nhưng 90 phút chỉ tăng lên 4.800.

Có vẻ Simulator đang chạm giới hạn phạm vi kiến thức còn lại.

Điều này hợp lý nếu đúng là đã hết kiến thức mục tiêu. Nhưng giao diện cần phân biệt:

- Đã tiếp cận hết phạm vi kiến thức.
- Đang dành thời gian củng cố.
- Đang luyện vận dụng.
- Đang luyện đề thi.

Không phải hết từ mới để học thì lợi ích của việc học thêm trở về 0.

### **3.3. Tổng số giờ học cũng cần đối chiếu**

Giả sử học mỗi ngày không nghỉ, để kiểm tra sơ bộ các dự báo:

| Nhịp học | Số ngày hoàn thành | Tổng giờ theo ngân sách |
| -------- | ------------------ | ----------------------- |
| 20 phút  | 1.609              | 536 giờ                 |
| 30 phút  | 928                | 464 giờ                 |
| 45 phút  | 581                | 436 giờ                 |
| 60 phút  | 437                | 437 giờ                 |
| 90 phút  | 359                | 539 giờ                 |

Đây chỉ là phép tính kiểm tra sơ bộ, chưa xét ngày nghỉ và thời gian thực tế sử dụng hết ngân sách.

Nhưng kết quả đặt ra một câu hỏi thú vị: tại sao học 45 phút/ngày lại cần tổng ngân sách khoảng 436 giờ, trong khi học 90 phút/ngày lại cần khoảng 539 giờ?

Có thể do giới hạn học mới mỗi ngày, khoảng nghỉ giữa các lần kiểm chứng, hoặc thời gian dư sau khi học hết kiến thức.

Simulator cần giải thích được điều này.

## **4. Thiếu tính năng quan trọng nhất: tính ngược từ mục tiêu**

Hiện tại Simulator đang hỏi người dùng:

> Sếp muốn học bao nhiêu phút mỗi ngày?

Rồi trả về ngày dự kiến hoàn thành.

Nhưng phần lớn người dùng JLPT sẽ muốn hỏi ngược lại:

**Tôi muốn thi N2 vào tháng 12/2027. Vậy mỗi ngày tôi cần học bao nhiêu phút?**

Đây mới là bài toán mà một AI Coach nên giúp người học giải quyết.

LINGORA · MÔ PHỎNG THEO MỤC TIÊU

# **Làm sao để kịp JLPT N2?**

Ngày thi mục tiêu

# **06/12/2027**

Thời gian còn lại

# **355 ngày**

SO SÁNH CÁC NHỊP HỌC

**20 phút/ngày**

13/05/2031

Chậm 1.254 ngày

**30 phút/ngày**

01/07/2029

Chậm 573 ngày

**45 phút/ngày**

19/07/2028

Chậm 226 ngày

**60 phút/ngày**

26/02/2028

Chậm 82 ngày

**90 phút/ngày**

10/12/2027

Chậm 4 ngày

**Coach nhận định**\
Trong các phương án hiện có, 90 phút/ngày là mức gần mục tiêu nhất. Tuy nhiên, chưa phương án nào dự báo hoàn thành đúng hạn.

Cần mô phỏng thêm nhịp học, số ngày học mỗi tuần và lượng kiến thức sếp đã biết trước khi đề xuất kế hoạch phù hợp.

Dùng số liệu trong ảnh; ngày thi là ngày sếp đã đặt trong app.

Em muốn có hai chế độ trong Simulator:

| Chế độ         | Câu hỏi                                              |
| -------------- | ---------------------------------------------------- |
| Theo thời gian | Nếu học X phút/ngày, tôi sẽ tiến được bao xa?        |
| Theo mục tiêu  | Muốn hoàn thành vào ngày X, tôi cần học như thế nào? |

Chế độ thứ hai cần để code tìm kiếm phương án phù hợp, AI chỉ giải thích và tư vấn.

Không được hứa người dùng sẽ thi đỗ chỉ vì hoàn thành phạm vi kiến thức đúng ngày.

# **5. Thiết kế lại “Sức mạnh của thêm một từ”**

Đây là phần em muốn thay đổi nhiều nhất về trải nghiệm.

Thông báo hiện tại ở nhịp 20 phút:

> Thêm 1 từ mỗi ngày học: sau một năm thêm 119 từ, nhưng bớt 59 mẫu và chữ Hán vì thời gian ôn tăng; tổng cộng vẫn thêm 60 mục.

Về mặt phân tích chi phí cơ hội, thông tin này hữu ích.

Nhưng về mặt tạo động lực, nó không hấp dẫn. Bởi vì hệ thống đang mô phỏng **chuyển ngân sách từ kiến thức này sang kiến thức khác**, chứ chưa phải nỗ lực học thêm.

Cần phân biệt hai kịch bản.

|                 | Thêm một từ trong 20 phút | Dành thêm thời gian học một từ |
| --------------- | ------------------------- | ------------------------------ |
| Tổng thời gian  | Không đổi                 | Tăng                           |
| Từ vựng         | Tăng                      | Tăng                           |
| Kanji, ngữ pháp | Có thể giảm               | Không chủ động cắt giảm        |
| Tải ôn          | Tăng                      | Tăng                           |
| Ý nghĩa         | Thay đổi trọng tâm        | Nỗ lực bổ sung                 |

Hiện tại Lingora đang sử dụng kịch bản bên trái nhưng đặt tên mang ý nghĩa của kịch bản bên phải.

## **6. Concept mới: Power of Small Efforts**

Thay vì chỉ có thêm một từ, hãy cho người dùng khám phá tác động của những nỗ lực nhỏ.

## **Một chút mỗi ngày**

Nỗ lực nhỏ, tích lũy lớn.

Nếu mỗi ngày học, sếp dành thêm thời gian cho...

Từ vựngKanjiNgữ pháp

# **+1 từ/ngày học**

+1

+3

+5

Số ngày học mỗi tuần

5 ngày6 ngày7 ngày

SAU MỘT NĂM

## **+365**

**từ có cơ hội tiếp cận thêm**

Sau 30 ngày

## **+30**

Sau 90 ngày

## **+90**

Sau 180 ngày

## **+180**

Một lượng kiến thức nhỏ mỗi ngày có thể trở thành một lượng đáng kể sau một năm.

Chưa tính tải ôn FSRS, giới hạn phạm vi kiến thức và thời gian học bổ sung cần thiết.

Prototype tương tác. Sếp có thể chỉnh số kiến thức học thêm và số ngày học mỗi tuần.

Đây là cách truyền đạt trực quan và hấp dẫn hơn.

Trong Lingora thật, sau khi hiển thị tiềm năng tích lũy, hệ thống cần tính tiếp xem người dùng thực sự phải dành thêm bao nhiêu phút để giới thiệu, luyện tập và ôn những kiến thức bổ sung đó.

Không chỉ lấy 365 nhân với số từ rồi coi đó là dự báo thực tế.

## **7. Em thích ý tưởng “Thêm 5 phút” hơn “Thêm 1 từ”**

Bởi vì người dùng dễ chủ động kiểm soát thời gian của mình hơn số lượng kiến thức.

Ví dụ, hôm nay sếp đã học đủ 20 phút. Nếu còn hứng thú, sếp có thể học thêm 5 phút mà không phải tự chọn học từ, Kanji hay ngữ pháp.

## **Thêm một chút thời gian**

Không cần thay đổi mục tiêu học hiện tại.

# **+5 phút/ngày học**

+2 phút+5 phút+10 phút+15 phút

Số ngày học mỗi tuần

5 ngày6 ngày7 ngày

THỜI GIAN TÍCH LŨY SAU MỘT NĂM

## **+30.4 giờ**

Tương đương khoảng 91 buổi học 20 phút.

1 tháng

**+2.5 giờ**

3 tháng

**+7.5 giờ**

6 tháng

**+15.0 giờ**

1 năm

**+30.4 giờ**

Phép tính tích lũy thời gian. Lingora thật sẽ dùng Forecast Engine để chuyển ngân sách bổ sung thành dự báo kiến thức và tiến độ.

**Chỉ thêm 5 phút mỗi ngày, sau một năm đã có thêm khoảng 30 giờ học nếu học đều cả tuần.**

Điều này dễ tạo động lực hơn việc nói rằng thêm 119 từ nhưng mất 59 mẫu ngữ pháp và Kanji.

Coach có thể tự phân bổ 5 phút bổ sung đó vào kỹ năng mà người dùng cần nhất.

## **8. Bổ sung mốc so sánh với mục tiêu, không chỉ sau một năm**

Hiện tại Simulator luôn lấy mốc sau một năm. Nhưng sếp đang có một kỳ thi cụ thể.

Em muốn cho phép lựa chọn:

- Sau 30 ngày.
- Sau 90 ngày.
- Đến ngày thi mục tiêu.
- Sau một năm.

Đặc biệt, ở mốc ngày thi, hệ thống nên cho biết còn bao nhiêu kiến thức chưa tiếp cận.

MINH HỌA · TIẾN ĐỘ ĐẾN NGÀY THI

# **Phạm vi kiến thức cần hoàn thành**

**Từ vựng**

85%

**Kanji**

78%

**Ngữ pháp**

100%

**Coach**

Theo kịch bản minh họa này, ngữ pháp đã được tiếp cận hết trước kỳ thi, nhưng Kanji và từ vựng vẫn cần bổ sung. Em sẽ ưu tiên hai kỹ năng đó khi sếp có thêm thời gian.

Số liệu giả định để minh họa giao diện, không phải dự báo thật của sếp.

Như vậy người dùng có thể hiểu mình thiếu gì, thay vì chỉ thấy thông báo "Dự kiến chậm 82 ngày".

## **9. Những câu hỏi Codex cần trả lời trước khi sửa Simulator**

| Câu hỏi                                            | Mục đích                           |
| -------------------------------------------------- | ---------------------------------- |
| Tại sao 20 → 30 phút rút ngắn 681 ngày?            | Kiểm độ hợp lý của mô hình         |
| Mỗi nhịp dành bao nhiêu phút để ôn, giảng, luyện?  | Giải thích nguyên nhân chênh lệch  |
| Có giới hạn số thẻ mới mỗi ngày không?             | Phát hiện nút thắt                 |
| Các nhịp dùng cùng số ngày học mỗi tuần không?     | Đảm bảo so sánh công bằng          |
| Khi hết ngữ pháp thì thời gian được chuyển đi đâu? | Kiểm tra phân bổ động              |
| Khoảng đệm 14 ngày được tính thế nào?              | Kiểm mốc hoàn thành                |
| Có đếm trùng từ vựng và Kanji không?               | Kiểm phạm vi kiến thức             |
| +1 từ là thêm ngân sách hay tái phân bổ?           | Đảm bảo đúng ý nghĩa               |
| Dữ liệu mới của người học ảnh hưởng dự báo ra sao? | Kiểm độ nhạy                       |
| Có thể dựng lại các dự báo cũ không?               | Giải thích thay đổi theo thời gian |

Em muốn Codex audit phần này bằng dữ liệu thật và in ra kết quả trung gian của bộ mô phỏng, thay vì chỉ kiểm ngày cuối cùng.

## **11. Định hướng em muốn chốt**

Em muốn Simulator của Lingora phục vụ ba nhu cầu khác nhau:

**Goal Simulator — Lập kế hoạch**

Tôi cần học như thế nào để đạt mục tiêu đúng hạn?

**What-if Simulator — Khám phá**

Nếu thay đổi thời gian và nhịp học thì tương lai sẽ khác thế nào?

**Power of Small Efforts — Tạo động lực**

Nếu hôm nay cố gắng thêm một chút, về lâu dài tôi sẽ nhận được gì?

Ba nhu cầu này có thể sử dụng chung Forecast Engine, không cần ba engine riêng.

Đánh giá của em hiện dựa trên các số liệu trong ảnh, chưa kiểm trực tiếp mã nguồn Simulator. Vì vậy, phần chênh lệch giữa 20 và 30 phút là nghi vấn cần xác minh, chưa phải lỗi thuật toán đã được chứng minh.

**Em muốn người dùng mở Simulator không chỉ để biết mình còn cách mục tiêu bao xa, mà còn cảm thấy mình có khả năng thay đổi tương lai đó bằng những nỗ lực vừa sức ngay hôm nay.**