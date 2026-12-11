Không nên loại bỏ toàn bộ lời AI chỉ vì có một lượt trả lời mới
Hiện tại:

AI tạo nhận định → Người dùng trả lời một câu → Nhận định AI hết hiệu lực → Chuyển sang lời do code soạn.

Cơ chế này an toàn về số liệu, nhưng vô tình khiến giá trị của AI tồn tại rất ngắn.

Ví dụ:
08:42 · AI tạo nhận địnhSếp có 14 thẻ đến hạn. Hôm qua sếp gặp khó khăn khi nhớ nghĩa của 以上. Em muốn ưu tiên củng cố trước khi học thêm.


08:45 · Người dùng đã ôn 8 thẻ14 thẻ đến hạn — Không còn chính xác.

Nhận định về lỗi nghĩa của 以上 — Vẫn có giá trị.

Chiến lược ưu tiên củng cố — Có thể vẫn phù hợp.


Em đề xuất tách lời Coach thành ba loại dữ liệu:
Live Facts — Dữ liệu trực tiếp
Code cập nhật tức thờiSố thẻ đến hạn, số phút đã học, số bài còn lại.



AI Insights — Nhận định
Giữ lại khi bằng chứng vẫn còn hiệu lựcĐiểm yếu, khó khăn, thói quen, nhận định về năng lực.



AI Strategy — Chiến lược
Chỉ thay đổi khi điều kiện liên quan thay đổiPhương pháp học, hướng củng cố, ưu tiên kiến thức.



Ví dụ đầu ra của AI có thể là:
{
  "insight": {
    "text": "Cần củng cố nghĩa của 以上",
    "evidence_ids": ["review_128"]
  },
  "strategy": {
    "type": "prioritize_weak_items",
    "reason": "Còn kiến thức nền tảng chưa chắc"
  },
  "live_metrics": [
    "due_count",
    "studied_minutes",
    "remaining_new_items"
  ]
}


Code chịu trách nhiệm lấy số mới nhất và render.

Như vậy Coach vẫn giữ được nhận định thông minh mà không cần gọi lại model mỗi khi sếp trả lời một câu.
3.2. Không nên chặn nhận xét AI chỉ bằng từ khóa
Việc sửa danh sách từ khóa từ «thưa» sang «còn thưa», «chưa đều», «thưa thớt» là một biện pháp vá lỗi hợp lý trong ngắn hạn.

Nhưng AI có thể diễn đạt cùng một nhận định bằng rất nhiều cách:
- Tần suất học chưa ổn định.
- Sếp chưa dành đủ thời gian.
- Việc học vẫn còn gián đoạn.
- Thói quen học chưa hình thành rõ ràng.
Không thể liệt kê hết.

Em muốn chuyển sang cơ chế Evidence Eligibility — xác định dữ liệu nào đủ điều kiện để AI đưa ra nhận định.
{
  "learner_age_days": 2,
  "observed_study_days": 1,
  "eligible_insights": [
    "early_learning",
    "recent_mistakes",
    "today_plan"
  ],
  "ineligible_insights": [
    "habit_consistency",
    "weekly_trend",
    "long_term_ability"
  ]
}


AI không được đưa ra kết luận về những loại nhận định chưa đủ dữ liệu. Validator kiểm tra loại nhận định và bằng chứng, thay vì chỉ kiểm tra câu chữ.

Điều này sẽ đặc biệt hữu ích nếu sếp muốn tiếp tục dùng Luna Low để tiết kiệm lượt gọi.
3.3. Bốn trạng thái người học chưa đủ linh hoạt
Kế hoạch đang định nghĩa bốn trạng thái: mới, đang giữ nhịp, gián đoạn và quay lại. Markdown đã dán (1).md


Em nghĩ nên tách thành hai chiều độc lập.
Lifecycle
Giai đoạn của người họcMới bắt đầu

Đang hình thành thói quen

Đang duy trì

Quay lại sau nghỉ


Learning Condition
Tình trạng học tậpĐúng nhịp

Có thể tăng tốc

Đang quá tải

Gặp lỗ hổng kiến thức

Chưa đủ dữ liệu



Một người dùng lâu năm vẫn có thể đang quá tải. Một người mới vẫn có thể tiếp thu rất nhanh. Một người vừa quay lại có thể không có thẻ đến hạn.

Tách hai chiều này giúp Coach hiểu người học tốt hơn mà không phải tạo hàng chục trạng thái kết hợp.
3.4. Mỗi ngày một lượt AI là tốt, nhưng cần có ngoại lệ
Em đồng ý không gọi AI liên tục. Tuy nhiên, nên có cơ chế làm mới khi xảy ra thay đổi thực sự quan trọng.
Sự kiện	Xử lý
Mở app lần đầu trong ngày	Tạo coach_daily
Trả lời một câu	Code cập nhật số liệu
Hoàn thành buổi học	Tạo coach_session
Sai lặp lại nhiều lần	AI phân tích và đề xuất can thiệp
Thay đổi mục tiêu	AI phân tích lại chiến lược
Thay đổi kế hoạch đáng kể	Làm mới nhận định nếu cần
Mở app nhiều lần	Dùng kết quả đã lưu

Cần kiểm thử thêm trường hợp mở hai tab đồng thời, AI trả kết quả muộn, đổi mục tiêu trong lúc AI đang xử lý và retry sau khi server bị ngắt.

Đây là các tình huống dễ làm dữ liệu Coach mất đồng bộ.
3.5. Phân biệt hoàn thành kế hoạch và hoàn thành mục tiêu thời gian
Bỏ bài đọc tùy chọn khỏi minutes_left là hợp lý nếu trường này mang nghĩa thời gian để hoàn thành nhiệm vụ bắt buộc.

Nhưng không nên đồng nhất nó với số phút còn thiếu để đạt mục tiêu 20 phút.

Ví dụ:
Thời gian học hôm nay

5/20 phút



Còn 15 phút để đạt mục tiêu thời gian.
Kế hoạch bắt buộc
Lấp lỗ hổng
1 phút
Học mới
5 phút
Còn khoảng 6 phút để hoàn thành kế hoạch bắt buộc.
Đọc hiểu tùy chọn
4 phút
Số liệu thời lượng nhiệm vụ chỉ để minh họa.