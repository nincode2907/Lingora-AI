Có năm điểm cần lưu ý
3.1. Không ép một mẫu ngữ pháp chỉ có một cách giảng
Bảy cách giảng là đủ để bắt đầu, nhưng nên coi chúng là phương pháp chính, không phải những nhóm loại trừ nhau.

Ví dụ mẫu ～たら có thể cần cả timeline và logic điều kiện.
MINH HỌA BÀI GIẢNG N4～たら

Thời điểmĐiều kiện

Khi một hành động đã xảy ra

家に帰ったら、電話します。

Khi về đến nhà, tôi sẽ gọi điện.
Cùng một mẫu ngữ pháp nhưng cần cách trực quan hóa khác nhau tùy trường hợp sử dụng.
Validator nên yêu cầu đủ khối chính của phương pháp được chọn, nhưng vẫn cho phép thêm khối của phương pháp khác khi cần thiết.
3.2. Làm thử không ảnh hưởng FSRS là đúng, nhưng không nên lãng phí bằng chứng
Đây là vấn đề có liên quan trực tiếp đến Knowledge Radar mà sếp muốn tích hợp.

Hiện tại lượt làm thử được ghi riêng, không tạo thẻ ôn, không ghi lỗi vào lịch ôn. Em đồng ý.

Tuy nhiên, giả sử sếp mở một mẫu N3 chưa nằm trong Unit hiện tại và làm đúng toàn bộ bài tập. Lingora nên ghi nhận rằng sếp đã thể hiện một phần năng lực ở mẫu đó.
Dữ liệu	Làm thử	Ôn chính thức
Ghi kết quả bài tập	Có	Có
Bằng chứng năng lực	Có	Có
Tự tạo thẻ FSRS	Không	Theo luồng học
Cập nhật lịch ôn	Không	Có
Phục vụ Knowledge Radar	Có	Có

Tách lịch ôn khỏi đánh giá năng lực, nhưng không tách bài làm thử khỏi hiểu biết của Coach về người học.

Đây sẽ là một nguồn dữ liệu rất giá trị cho Radar mà không cần tạo thêm câu hỏi.
3.2. Làm thử không ảnh hưởng FSRS là đúng, nhưng không nên lãng phí bằng chứng
Đây là vấn đề có liên quan trực tiếp đến Knowledge Radar mà sếp muốn tích hợp.

Hiện tại lượt làm thử được ghi riêng, không tạo thẻ ôn, không ghi lỗi vào lịch ôn. Em đồng ý.

Tuy nhiên, giả sử sếp mở một mẫu N3 chưa nằm trong Unit hiện tại và làm đúng toàn bộ bài tập. Lingora nên ghi nhận rằng sếp đã thể hiện một phần năng lực ở mẫu đó.
Dữ liệu	Làm thử	Ôn chính thức
Ghi kết quả bài tập	Có	Có
Bằng chứng năng lực	Có	Có
Tự tạo thẻ FSRS	Không	Theo luồng học
Cập nhật lịch ôn	Không	Có
Phục vụ Knowledge Radar	Có	Có

Tách lịch ôn khỏi đánh giá năng lực, nhưng không tách bài làm thử khỏi hiểu biết của Coach về người học.

Đây sẽ là một nguồn dữ liệu rất giá trị cho Radar mà không cần tạo thêm câu hỏi.
3.4. ScienceIndicator đang có điều kiện hiển thị chưa hợp lý
Báo cáo ghi:
Chỉ hiện phương pháp sau khi sếp đã thực sự học bài đó, tức là đã làm thử hoặc đã có thẻ ôn.

Em nghĩ điều kiện này cần sửa nhẹ.

Người dùng đang xem một sơ đồ trao nhận thì phương pháp trực quan đã được sử dụng để trình bày bài giảng, kể cả khi họ chưa làm bài tập.

Ngược lại, có thẻ ôn không chứng minh người dùng đã thực hiện một hoạt động học cụ thể.
Hoạt động	Khi nên hiện phương pháp
Đang xem sơ đồ giảng bài	Khi sơ đồ phù hợp thực sự xuất hiện
Đang tự nhớ đáp án	Khi thực hiện bài luyện truy xuất
Ôn ngắt quãng	Khi học theo lịch FSRS
Thang gợi ý	Khi sử dụng cơ chế gợi ý tương ứng
Làm bài phân biệt hai mẫu	Khi bài đối chiếu xuất hiện

Nên gắn ScienceIndicator với hoạt động hoặc thiết kế bài giảng, không gắn với điều kiện đã sở hữu thẻ ôn.
3.5. Kiểm tra ví dụ bằng chuỗi ký tự có thể loại nhầm câu đúng
Báo cáo nói mỗi ví dụ phải chứa đúng mẫu đang học.

Nếu máy chủ kiểm bằng cách tìm chuỗi chính xác, cần lưu ý những mẫu có biến đổi hình thái.

Ví dụ:
Mẫu gốc	Ví dụ hợp lệ
～たい	食べたくない
～そうだ (có vẻ)	おいしそうです
～わけにはいかない	休むわけにはいかなかった
～ている	日本語を勉強しています

Không nên vì validator quá cứng mà AI chỉ tạo những ví dụ đơn giản, luôn sử dụng đúng một dạng nguyên mẫu.

Em chưa xem cách validator được triển khai, nên chỉ cần kiểm tra trường hợp này, không mặc định rằng code hiện tại có lỗi.

4. Đợt 6 — Reading Studio
Theo tài liệu đính kèm, Đợt 6 đã có bật tắt furigana, tra từ, tô từ đang học, dịch từng câu, dẫn chứng đáp án, chế độ học và luyện thi, đồng thời tách quản trị AI khỏi màn Coach. coach-plan(5).md


Em đồng ý giữ nguyên phạm vi này. Chỉ muốn bổ sung một yêu cầu quan trọng: bài đọc phải kết nối với những kiến thức người dùng đã học.
LINGORA READING STUDIOMột ngày cuối tuần


Chế độ học
[x] Furigana


にちようび日曜日は、友達とこうえん公園へ行きました。
公園でにほんご日本語を勉強してから、ひるごはん昼ご飯を食べました。

Xem bản dịch 
何をしてから、昼ご飯を食べましたか。
Họ đã làm gì trước khi ăn trưa?日本語を勉強しました。家に帰りました。買い物をしました。
Phương pháp học được áp dụng

Prototype tương tác: bật tắt furigana, bấm từ màu xanh và trả lời câu hỏi. Không kết nối Lingora thật.
Bài đọc không chỉ là một nội dung bổ sung. Nó còn là nơi kiểm chứng xem các từ, Kanji và ngữ pháp đã học có thực sự trở thành năng lực đọc hiểu hay chưa.
5. Knowledge Radar — Tính năng cuối cùng trước khi merge
Em nghĩ phiên bản đầu của Radar chỉ cần giải quyết đúng ý tưởng thực tế ban đầu của sếp, chưa cần triển khai toàn bộ Learning Opportunity Engine.

Phạm vi Radar MVP
Chức năng	Trước merge
Câu hỏi thăm dò kiến thức chưa học	Có
Phát hiện kết quả tốt ngoài dự kiến	Có
Tận dụng kết quả làm thử ngữ pháp	Có
Ghi nhận học bên ngoài qua chat	Có
Kiểm chứng qua các buổi học tiếp theo	Có
Tự giảm ưu tiên kiến thức đã xác nhận	Có
Tính lại dự báo lộ trình	Có
Coach thông báo phát hiện tiến bộ	Có
Tự phân tích video YouTube	Để sau
IRT, Bayesian Knowledge Tracing	Để sau
Hệ thống đánh giá lại toàn bộ trình độ	Để sau
Các tình huống đời sống khác	Backlog

Radar MVP nên hoạt động được bằng code và dữ liệu mẫu ngay cả khi AI chưa chạy thật. AI sẽ giúp diễn giải phát hiện và trò chuyện với người dùng sau khi tích hợp.

Không cần xây thêm Learner Memory Engine mới.