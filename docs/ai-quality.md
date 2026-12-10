# Chất lượng AI theo chức năng (mục #40, đánh giá ban đầu)

Ngày chạy: 10/12/2026. Model `gpt-6-luna` qua codex-server `/chat`, gọi từ container `rust:1-bookworm`
(`http://host.docker.internal:15600/chat`, `Host: codex-server.localhost`) bằng `ai_probe`. Bộ mẫu cố định ở
`server/tests/fixtures/ai_probe/` (3 mẫu cho `word_enrich`, `kanji_enrich`; 2 mẫu cho 11 loại còn lại; 28 mẫu).
`ai_probe` dùng đúng lời nhắc và phần kiểm khuôn của hàng đợi; phần kiểm cần CSDL (câu ví dụ chứa đúng mục trong
kho, liên kết «dễ nhầm» còn không) không chạy.

**Giới hạn:** mỗi loại chỉ 2–3 mẫu, chạy 2 lời gọi song song trên codex-server dùng chung, nên thời gian có cả
phần chờ hàng của codex-server. Đây là ước lượng ban đầu, không phải đo thống kê. Nhận xét tiếng Việt do người
viết tài liệu này đọc đầu ra thật; chưa có người bản ngữ Nhật soát.

## Kết quả kiểm khuôn

| Loại việc | `low` qua khuôn | `low` thời gian TB / lớn nhất | `medium` | `high` |
|---|---|---|---|---|
| `word_enrich` | 3/3 | 11,4 / 13,7 giây | – | – |
| `kanji_enrich` | 3/3 | 7,6 / 9,3 giây | – | – |
| `topic_tag` (8 từ/lần) | 2/2 | 45,5 / 49,8 giây | – | – |
| `grammar_enrich` | 2/2 | 9,5 / 13,3 giây | – | – |
| `grammar_exercises` | 1/2 | 29,4 / 50,6 giây | 2/2 (9,7 / 10,6 giây) | – |
| `mistake_analysis` | 2/2 | 24,7 / 43,4 giây | – | – |
| `grammar_contrast` | 2/2 | 14,3 / 16,6 giây | – | – |
| `grammar_reexplain` | 2/2 | 43,4 / 45,8 giây | – | – |
| `doc_extract` | 2/2 | 7,1 / 7,2 giây | – | – |
| `doc_item_enrich` | 1/2 | 118 / **180 giây (hết giờ)** | 2/2 (13,3 / 14,5 giây) | – |
| `reading_passage` | 1/2 | 8,1 / 8,5 giây | 1/2 (25,2 / 40,4 giây) | 2/2 (14,1 / 17,6 giây) |
| `plan_review` | 2/2 | 4,7 / 5,0 giây | – | – |
| `progress_evidence` | 0/2 | 23,2 / 36,6 giây | 0/2 (30,7 / 52,3 giây) | 2/2 (38,5 / 39,6 giây) |
| **Tổng** | **23/28** | | 5/8 | 4/4 |

`medium` và `high` chỉ chạy lại cho các loại trượt ở `low` (theo kế hoạch, để đỡ tốn quota).

## Nhận xét theo chức năng

### Soạn từ (`word_enrich`) — tốt ở `low`
- Nghĩa tiếng Việt đúng và đủ nghĩa phụ: 勉強 có cả «giảm giá»; 大丈夫 có «ổn, không sao», «an toàn».
- Cảnh báo Hán Việt đúng chỗ, đúng loại bẫy mà app muốn bắt: 勉強 → «Âm Hán Việt «miễn cường» dễ khiến người Việt
  liên tưởng đến «miễn cưỡng», nhưng 勉強 thường có nghĩa là học tập.» 電車 không có bẫy thì để `null`.
- Lệch nhỏ: 電車 dịch nghĩa đầu là «tàu hỏa» (nên là «tàu điện», tàu hỏa là 汽車). Câu ví dụ ngắn, đúng cấp N5
  («毎日勉強します。»).

### Soạn kanji (`kanji_enrich`) — tốt ở `low`
- Nghĩa đúng. Với 峠 (chữ do Nhật đặt ra, không có âm Hán Việt), AI để trống `han_viet` thay vì bịa âm: đúng luật.
- Mẹo nhớ dựa đúng thành phần đã gửi (休: «người 亻 tựa vào cây 木 để nghỉ ngơi»). Hai trên ba mẹo có câu thừa
  «Đây chỉ là mẹo liên tưởng để ghi nhớ chữ.»

### Gắn chủ đề (`topic_tag`) — dùng được, chậm
- 15/16 từ hợp lý (電車 → `travel_places`, 風邪 → `body_health`, やっぱり → `other`). Một chỗ đáng bàn:
  給料 «lương» → `shopping` (hợp với `school_work` hơn).
- Chậm nhất trong các việc ngắn (41–50 giây cho 8 từ); app gửi 40 từ mỗi lần nên một lần có thể lâu hơn nhiều.
  Chưa thử lô 40 từ.

### Giải thích ngữ pháp (`grammar_enrich`) — tốt ở `low`
- 〜てもいい: «được phép…», giải thích kèm cách ghép và câu ví dụ đúng. Mẫu cần biết trước chọn đúng trong danh
  sách (〜て; với 〜ようにする chọn 〜ように và 辞書形).

### Bài tập ngữ pháp (`grammar_exercises`) — `low` không ổn định
- Mẫu 1 (〜たことがある) tốt ở cả `low` lẫn `medium`: đủ 4 dạng, phương án nhiễu đúng loại (行きたい, 行っている).
- Mẫu 2 (〜ばかり) ở `low` trượt khuôn: ô điền chỗ trống có đáp án lặp «ばかり, ばかり, ばかりして». Ở `medium` qua
  khuôn nhưng câu chọn đáp án «休みの日は、家で＿＿テレビを見ています。» vẫn gượng (tự nhiên hơn là
  «家でテレビばかり見ています»), và phương án nhiễu «すぎる» sai dạng ngữ pháp nên quá dễ loại.

### Phân tích lỗi sai (`mistake_analysis`) — qua khuôn ở `low`, một lời giải thích kana sai
- Cả hai mẫu qua khuôn (2/2) và đúng nhóm lỗi. Mẫu ngữ pháp: nhầm 〜てはいけません với 〜てもいいです, chọn
  đúng `confused_pattern_id`. Mẫu kana: gõ «あらたしい» thay cho «あたらしい» (hai âm đổi chỗ là た và ら), nhưng
  lời giải thích nói «đảo vị trí âm あ và ら» — **sai chi tiết**: あ vẫn đứng đầu, đúng ra là た và ら. Nhóm lỗi
  đúng, lời giải thích kana sai; khuôn không bắt được kiểu sai này. Một lần mất 43 giây.

### Đối chiếu hai mẫu (`grammar_contrast`) — tốt ở `low`
- は/が và 〜ために/〜ように: giải thích đúng trọng tâm (động từ ý chí ↔ khả năng/trạng thái), câu ví dụ chuẩn
  («漢字が読める＿＿、毎日練習しています。» → ように).
- Rủi ro nhỏ: «わたし＿＿学生です。» lấy は làm đáp án duy nhất, trong khi が cũng đúng ngữ pháp trong ngữ cảnh trả
  lời «ai là học sinh».

### Giảng lại (`grammar_reexplain`) — tốt về nội dung, chậm
- Bám đúng lỗi đã gửi: «không nói 行くば hay 食べば»; với 〜てしまう so sánh đúng với 〜ておく.
- Dùng `**đậm**` kiểu Markdown trong chữ; giao diện hiện chữ thuần nên sẽ thấy dấu `**`. 41–46 giây mỗi lần.

### Rút từ tài liệu (`doc_extract`) — tốt ở `low`
- Rút đúng dạng từ điển (行きました → 行く, お忙しい → 忙しい), chọn đúng mẫu trong danh sách (〜たい, 〜と思う,
  〜までに, 〜ていただけますか), không chọn mẫu không có (〜てから, 〜ながら). Nhanh (7 giây).

### Soạn mục theo tài liệu (`doc_item_enrich`) — nên dùng `medium`
- Ở `low`, mẫu 資料 hết 180 giây không có trả lời; ở `medium` cùng mẫu xong trong 14,5 giây. Chưa rõ do effort hay do
  codex-server đang bận lúc đó (một lần chạy).
- Nội dung tốt: 資料 → «tài liệu, tư liệu»; 〜までに → «trước hoặc chậm nhất vào một thời hạn», bài tập đúng trọng tâm
  (phân biệt まで/までに).

### Bài đọc (`reading_passage`) và bằng chứng tiến bộ (`progress_evidence`) — cần `high`
- Lỗi chính, lặp lại ở `low` và `medium`: đoạn văn quá ngắn (67, 84, 94, 97, 102 ký tự trong khi khuôn cần
  150–400). Bản sao kho thật (bản xem thử của lab, chụp màn `#/ai`) cũng có một việc `reading_passage` đang chờ thử lại vì
  cùng lý do (118 ký tự). Ở `high` cả 4 mẫu đạt
  (161–203 ký tự).
- Chế độ `document` (AI chỉ soạn câu hỏi cho đoạn trích): tốt cả ở `low`, câu hỏi bám đúng đoạn.
- Ở `high`, đoạn văn tự nhiên, đúng cấp. Nhưng `progress_evidence` mẫu 2 chèn furigana trong ngoặc
  («電車（でんしゃ）») và một câu giảng ngữ pháp vào giữa bài («日本語の「〜たい」は、したいことを言うときに使います。»)
  để đủ độ dài. Cả hai vẫn qua khuôn nên phần kiểm hiện tại không bắt được.

### Rà lộ trình tuần (`plan_review`) — tốt ở `low`
- Tóm tắt đúng số liệu đã gửi (4/7 ngày, 9,5 phút, 72%, 140 thẻ đến hạn), đề xuất hợp lý (20 → 15 phút khi học ít
  hơn kế hoạch; 15 → 25 phút khi học nhiều hơn). Nhanh nhất (4–5 giây).

## Giả thuyết của kế hoạch

- **H1** (`/chat` nhận `model`, `reasoning`): đúng. `curl` thật trả 200 với `low`, `medium`, `high`; `reasoning: "foo"`
  trả 400.
- **H2** (đổi cài đặt không làm việc đã xong chạy lại): đúng, có test
  `kind_override_wins_and_changing_settings_does_not_rerun_done_jobs`.
- **H3** (`low` đủ cho việc ngắn): chưa bác bỏ. `word_enrich`, `kanji_enrich`, `topic_tag`, `mistake_analysis` qua khuôn
  10/10; nghĩa tiếng Việt sai rõ: 0 mẫu (lệch nhỏ: 電車 «tàu hỏa», 給料 → `shopping`; riêng `mistake_analysis` có một lời giải thích sai chi tiết kana: «đảo あ và ら» thay vì た và ら). Mẫu còn nhỏ.
- **H4** (180 giây đủ cho `high`): ở `high` lời gọi lâu nhất là 39,6 giây. Nhưng ở `low` đã có một lời gọi
  `doc_item_enrich` hết 180 giây. Chỉ ghi lại để sếp quyết, không nới thời gian chờ.

## Đề xuất (chờ sếp quyết, ngoài phạm vi mục #40)

1. Trong Lingora Coach, đặt mức riêng `high` cho `reading_passage` và `progress_evidence`, `medium` cho
   `grammar_exercises` và `doc_item_enrich`; giữ `low` cho các loại còn lại. App chưa tự đặt sẵn: mặc định vẫn là
   `gpt-6-luna` / `low` theo yêu cầu.
2. Sửa lời nhắc bài đọc: nói rõ số câu hoặc số ký tự tối thiểu, cấm furigana trong ngoặc và câu giảng ngữ pháp.
   Có thể thêm phần kiểm bắt dấu ngoặc furigana.
3. Lời nhắc `grammar_reexplain`, `kanji_enrich`: cấm Markdown và câu thừa kiểu «Đây chỉ là mẹo…».
4. Phần kiểm `grammar_exercises`: bắt phương án nhiễu khác dạng với đáp án đúng (khó kiểm máy; có thể để sếp sửa tay).
