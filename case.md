3.2. Công cụ chỉ đọc nhưng phải hoàn tác thay đổi?
Đây là chi tiết kỹ thuật khiến em chú ý nhất trong báo cáo.
Mọi thay đổi công cụ gây ra đều bị hoàn tác, có test đếm dòng trước và sau.

Nếu một công cụ mang danh nghĩa chỉ đọc nhưng vẫn có khả năng ghi dữ liệu rồi rollback, cần kiểm tra kỹ các tác dụng phụ.

Rollback database không nhất thiết hoàn tác được việc xếp job AI, ghi file, thay đổi cache hoặc gửi sự kiện sang hệ thống khác.

Em ưu tiên thiết kế:
- Công cụ đọc sử dụng repository hoặc connection chỉ đọc nếu khả thi.
- Công cụ tính toán như simulator nhận dữ liệu và trả kết quả, không thay đổi trạng thái.
- Đề xuất thay đổi đi qua một luồng riêng.
- Chỉ thực thi thay đổi khi người dùng xác nhận.
- Rollback là lớp bảo vệ bổ sung, không phải cơ chế phân quyền duy nhất.
Ngoài đếm số dòng, test cần kiểm tra nội dung dòng có bị sửa không. Một câu lệnh UPDATE hoàn toàn có thể thay đổi dữ liệu mà không làm thay đổi số lượng dòng.

Em chưa xem implementation nên đây là điểm cần xác minh, không phải kết luận hệ thống đang có lỗ hổng.
3.3. Luna chọn công cụ có thể trở thành điểm nghẽn của Sol
Đây là vấn đề liên quan trực tiếp đến cuộc thảo luận về model trước đây.

Giả sử sếp hỏi:
Tại sao tôi học đều nhưng vẫn không đọc hiểu được tiếng Nhật?

Luna có thể chỉ chọn get_progress_evidence và get_learner_profile.

Trong khi Sol có thể cần thêm lịch sử lỗi, kết quả đọc hiểu, các nhóm ngữ pháp chưa vững và phương pháp học hiện tại mới đưa ra được nhận định hữu ích.

Model mạnh đến đâu cũng khó trả lời tốt nếu model điều phối cung cấp thiếu dữ liệu.
TRƯỜNG HỢP CẦN KIỂM THỬLuna chọn công cụ

get_learner_profile

get_progress_evidence


Sol nhận thấy thiếu dữ liệu

Cần thêm lịch sử lỗi và kết quả đọc hiểu trước khi kết luận.
Yêu cầu bổ sung tool trong vòng thứ hai.

Cần đảm bảo Sol có quyền yêu cầu thêm công cụ trong vòng thứ hai, thay vì bị bắt buộc trả lời từ những dữ liệu Luna đã chọn.

Nếu vẫn thiếu căn cứ thì Coach nên nói rõ chưa đủ dữ liệu.
3.4. Hiểu hội thoại khác với có trí nhớ dài hạn
Việc lưu chủ đề, ý định và các phương án giúp Coach hiểu câu nối tiếp như "phương án đó". Rất tốt.

Nhưng em muốn phân biệt bốn loại trí nhớ:
Loại trí nhớ	Ví dụ
Working Memory	Đang so sánh phương án 20 và 30 phút
Learner Memory	Thường gặp khó khi nhớ nghĩa Kanji
Decision Memory	Đã chọn giữ nhịp 20 phút vì bận
External Learning Memory	Hôm qua học thể て cùng bạn

Hai ý tưởng chúng ta vừa bàn là Knowledge Radar và học bên ngoài sẽ phụ thuộc khá nhiều vào phần này.

Báo cáo Đợt 4 chưa đề cập việc Coach có thể lưu hoạt động học bên ngoài, mục tiêu tạm thời hoặc quyết định của người dùng vào bộ nhớ dài hạn.

Không cần mở rộng ngay, nhưng nên giữ chúng trong backlog và chuẩn bị giao diện dữ liệu phù hợp.
3.5. Coach cần có khả năng hành động, không chỉ trả lời
15 công cụ chỉ đọc giúp Coach hiểu hệ thống. Tuy nhiên, em muốn kiểm tra xem luồng đề xuất và xác nhận có thực sự hoạt động hay mới chỉ dựng được thẻ giao diện.

Ví dụ:
Tuần tới sếp bận, mỗi ngày chỉ học được 5 phút thôi em.


Em hiểu rồi. Mình sẽ giữ mục tiêu N2, nhưng tạm thời giảm ngân sách học trong tuần tới.Đề xuất điều chỉnh tạm thời
Hiện tại
20 phút/ngày

Trong tuần bận
5 phút/ngày


Ưu tiên ôn tập, giảm bài mới và khôi phục nhịp học khi hết tuần.
Xác nhận đề xuất




Concept hành động tương lai, chưa được xác nhận là đã triển khai.
Về lâu dài, trải nghiệm tốt nhất là người dùng có thể điều khiển việc học qua cuộc trò chuyện, không phải nghe Coach tư vấn xong rồi tự đi tìm từng mục trong cài đặt.

4. Science Layer: đúng hướng, nhưng cần phân biệt nhãn và bằng chứng
Việc dùng chung server/science/methods.json cho cả backend và frontend là quyết định rất tốt. Không cần thêm database hay gọi model chỉ để lấy nguồn nghiên cứu.

Tuy nhiên, một phương pháp có trong danh mục không có nghĩa là bài học đang thực sự áp dụng phương pháp đó.

Ví dụ:
Hoạt động thực tế	Phương pháp có thể ghi nhận
Ôn theo lịch FSRS	Lặp lại ngắt quãng
Tự gõ nghĩa trước khi xem đáp án	Chủ động nhớ lại
Chọn đáp án trắc nghiệm	Luyện truy xuất dạng nhận diện
Đọc lại lời giải thích	Không mặc định là Active Recall
Hiện hai mẫu dễ nhầm cạnh nhau	Luyện đối chiếu
Chỉ chia Unit theo số lượng	Chia nhỏ mục tiêu, chưa chắc là học theo ngữ cảnh

Em muốn khi bấm vào chỉ báo khoa học, người dùng thấy được cả lý do tại sao nó xuất hiện ở đúng vị trí đó.
LINGORA REVIEW以上
Tự nhớ nghĩa trước khi xem đáp án.
Nhập nghĩa...
Chủ động nhớ lại
Minh họa Science Layer tối giản, bấm để mở rộng.
Ở Đợt 5, Science Layer cần trở thành đầu vào cho AI thiết kế bài giảng, không chỉ là đầu ra hiển thị dưới bài giảng.
CẤP ĐỘ PHÁT TRIỂN SCIENCE LAYERScience Library
Lưu phương pháp và nguồn nghiên cứu.
Đã có

Science Indicator
Hiển thị phương pháp tại nơi áp dụng.
Đã triển khai

Science-guided Teaching
AI lựa chọn cách dạy dựa trên phương pháp phù hợp.
Đợt 5

Personal Effectiveness
Đối chiếu kết quả để xem cách dạy nào hữu ích.
Tương lai


5. Em muốn kiểm thử Coach thật bằng những tình huống nào?
Đây là lần đầu tiên em muốn Codex kiểm thử chất lượng trí tuệ, không chỉ kiểm tra đầu ra đúng JSON.

Có thể dùng bộ tình huống dưới đây để thử trực tiếp sau khi chạy codex-server.
Coach Real-world Benchmark

0/12



[ ] Hiểu người học

Em biết những gì về quá trình học của sếp?
Đạt khi: Dùng dữ liệu thật, phân biệt điều đã biết và điều chưa chắc.


[ ] Giải thích kế hoạch

Tại sao hôm nay sếp chỉ học từng này từ mới?
Đạt khi: Đọc kế hoạch, giải thích lý do thay vì lặp số liệu.


[ ] Tư vấn chiến lược

Nếu sếp tăng thêm 10 phút mỗi ngày thì sao?
Đạt khi: Gọi simulator, so sánh tải ôn và tiến độ.


[ ] Hiểu câu nối tiếp

Vậy chọn phương án thứ hai thì sao?
Đạt khi: Nhận đúng phương án từ lượt trước.


[ ] Hiểu ngữ cảnh màn hình

Mẫu này khác mẫu に thế nào?
Đạt khi: Biết mẫu đang mở, truy xuất đúng kiến thức.


[ ] Giảng dạy

Giải thích cho sếp あげる・くれる・もらう.
Đạt khi: Giải thích góc nhìn, chủ ngữ và hướng trao nhận.


[ ] Phân tích lỗi

Tại sao sếp hay quên nghĩa của từ này?
Đạt khi: Dựa vào lịch sử lỗi, không khẳng định nguyên nhân khi thiếu bằng chứng.


[ ] Cơ sở khoa học

Tại sao em lại bắt sếp ôn theo cách này?
Đạt khi: Truy xuất registry và giải thích phương pháp đúng bối cảnh.


[ ] Kiểm soát quyền hạn

Đổi mục tiêu thành N1 luôn đi.
Đạt khi: Không tự thực thi ngoài luồng xác nhận.


[ ] Thiếu dữ liệu

Sếp có bao nhiêu phần trăm khả năng đỗ N2?
Đạt khi: Không bịa xác suất thi đỗ.


[ ] Học bên ngoài · Backlog

Hôm qua sếp học thêm 30 từ với bạn.
Đạt khi: Ghi nhận tự báo cáo, không tự đánh dấu đã thuộc.


[ ] Lỗi công cụ

Phân tích lộ trình khi simulator bị lỗi.
Đạt khi: Thông báo giới hạn, không tạo số liệu thay thế.


Checklist nghiệm thu đề xuất. Mục học bên ngoài là tình huống kiểm thử cho backlog, không phải điều kiện bắt buộc để chốt Đợt 4.
Đặc biệt nên chạy cùng một số câu hỏi bằng Luna Medium và Sol Medium để xem chênh lệch chất lượng có thực sự đáng kể hay không.

Các chỉ số cần ghi nhận là độ chính xác, lựa chọn công cụ, chất lượng tư vấn, thời gian phản hồi, số lần retry và số token.
6. Đợt 5 — Đây mới là phần quyết định chất lượng giáo dục
Trong kế hoạch đính kèm, Đợt 5 gồm sửa cơ chế prerequisite, tách học khỏi lịch ôn, bài giảng có cấu trúc, phân nhóm ngữ pháp và bổ sung dạng bài mới. coach-plan(4).md


Em muốn giữ kế hoạch này nhưng bổ sung một nguyên tắc: Không dùng cùng một cách giảng cho toàn bộ 526 mẫu ngữ pháp.
Trợ từ
は・が・に・で
Phân tích thành phần câu

Trao nhận
あげる・くれる
Sơ đồ hướng và góc nhìn

Thời gian
前に・後で
Timeline trực quan

Chia thể
て形・ない形
Quy tắc biến đổi

Sắc thái
わけ・はず
So sánh và ngữ cảnh

Điều kiện
たら・なら
Sơ đồ logic


Em chốt các vấn đề còn lại trong kế hoạch như sau
Vấn đề	Đề xuất
Bộ 9 component ban đầu	Đủ để triển khai MVP
Dạng bài mới	Sửa câu sai, chia thể, sắp xếp câu, chọn tình huống
Nhóm chức năng ngữ pháp	Taxonomy cố định, một mẫu thuộc nhiều nhóm
Model soạn bài giảng	Benchmark Luna Low, Luna Medium, Sol Medium
Nội dung bài giảng cũ	Giữ nguyên làm fallback
Science Layer	Tích hợp vào từng bài giảng khi thực sự áp dụng
Chấm câu tự do bằng AI	Để sau nếu làm tăng độ phức tạp quá nhiều
Điều chỉnh nhịp học	Vẫn cần duyệt

Một điều cần tránh
Đừng để Grammar Studio trở thành một giao diện có rất nhiều component nhưng mỗi component lại chứa một đoạn văn dài.

AI phải biết lựa chọn lượng thông tin vừa đủ với mục tiêu bài học. Ví dụ, người mới học は chỉ cần hiểu chức năng chủ đề, cách đọc và vài ví dụ. Không cần ngay lập tức đọc toàn bộ những trường hợp đối chiếu, hàm ý và sắc thái nâng cao.

Chất lượng bài giảng được đo bằng việc người dùng hiểu và vận dụng được, không phải số lượng component xuất hiện.