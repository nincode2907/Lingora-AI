# Kế hoạch: Lingora Coach hiểu người học

Rút từ `nhanxet.md` (7 vòng nhận xét) và `nguphapnhanxet.md` (module Ngữ pháp), đối chiếu với mã ngày 11/12/2026. Tệp này là kế hoạch của đợt nâng cấp; mốc sản phẩm vẫn ở `docs/plan.md`. Văn mẫu của Coach ở `docs/coach-mau.md`.

## Đích đến

Mỗi sáng sếp mở app không phải nghĩ «học gì, bao nhiêu, theo cách nào»: Coach đã chuẩn bị và giải thích được. Vòng lặp cần chạy thật:

**Hiểu người học → Xây chiến lược → Dạy → Đánh giá → Điều chỉnh.**

Năm câu Coach phải trả lời được bằng số thật:

1. Tại sao tôi học điều này?
2. Tôi nên học bao nhiêu?
3. Tôi đang tiến bộ thật không?
4. Nếu tiếp tục, tôi sẽ đạt được gì?
5. Có cách nào hiệu quả hơn không?

## Giữ nguyên

- Rust, SQLite, FSRS, phần tính toán do code làm và có test.
- Quả cầu Coach, màu thương hiệu, thanh điều hướng, màn hoàn thành buổi học.
- Hàng đợi việc AI, khuôn cố định, kiểm rồi mới lưu, nội dung sửa tay luôn thắng.
- Thang gợi ý và cách chấm (gợi ý → «Khó», xem đáp án → «Quên»), tô đáp án đúng khi chọn sai.
- Kho 526 mẫu ngữ pháp, liên kết, «soạn lại» giữ bản sửa tay.
- Không viết lại phần lõi học (FSRS, chấm bài, lộ trình), không gọi AI liên tục, không thêm độ phức tạp khi chưa chứng minh được giá trị (nhắc lại khi hoàn thiện đợt 1, 11/12/2026).

## Luật đã đổi (11/12/2026, sếp duyệt)

Ghi trong `AGENTS.md`, mục «Luật về AI».

| Luật | Trước | Sau |
| --- | --- | --- |
| Chat với Coach | Chưa mở | Mở: mỗi câu sếp gửi được gọi AI, trả lời qua bộ công cụ cố định |
| Sự kiện chạy AI nền | Xong buổi học, tổng kết tuần, cột mốc, đổi mục tiêu | Thêm: sang ngày mới (lần mở đầu của ngày), phát hiện lỗi lặp lại |
| Unit của lộ trình | Code chia theo số lượng | AI đặt tên và nhóm Unit trong phạm vi mục code đã chọn |
| Bài giảng | Một đoạn văn | Các khối thuộc bộ khối cố định; AI chọn khối, trả dữ liệu |
| Nhịp học mới mỗi ngày | Code tính | Coach được đề xuất đổi, sếp duyệt |

Không đổi: chấm bài, lịch ôn, thống kê do code; AI không bịa từ; không XP, linh vật, bảng xếp hạng; không nghe nói.

## Hiện trạng theo nhận xét

| Nhận xét | Mã hiện tại | Đợt |
| --- | --- | --- |
| Coach nói «nhịp học còn thưa» ở ngày thứ hai | Sự kiện `study_days` là «1/7 ngày», không biết ngày bắt đầu | 1 |
| Lời Coach sáng nay giống tối qua | Thẻ AI được giữ 30 giờ (`BRIEF_FRESH_HOURS`) | 1 |
| Lời Coach như một câu mẫu | `coach/brief.rs::rule` chỉ dùng số thẻ đến hạn | 1 |
| Coach không nhớ hôm qua sai gì | Nhật ký có `hints_used`, `gave_up` nhưng Coach không đọc | 1 |
| «12 thẻ» là bao nhiêu từ, Kanji, mẫu | `/today` chỉ có số thẻ | 1 |
| Quick tính trùng thời gian | `planRows` coi Quick là một việc | 1 |
| «Còn N phút» cộng cả bài đọc | `minutes_left` cộng mọi khối chưa xong | 1 |
| Hero quá cao, khu Kanji ở Hôm nay | `Home.svelte` | 1 |
| Header che thanh tiến độ khi học | Thanh trên vẫn hiện, không cuộn về đầu mỗi câu | 2 |
| Sai mà không được dạy lại | Có tô đáp án đúng; chưa có ví dụ phân biệt | 2 |
| Giải thích ngữ pháp quá dài khi ôn | `GrammarCard` hiện cả `explanation_vi` | 2 |
| Nút quản lý thẻ chiếm chỗ | «Đã biết», «Bỏ từ này» là nút to | 2 |
| «Xong hôm nay» khi chưa đạt mục tiêu | `Quick.svelte` | 2 |
| Thẻ Kanji không có từ ghép | `KanjiBrief` không có trường từ | 2 |
| Mô phỏng chỉ đổi ngày | `roadmap::simulator` có số từ, Kanji, mẫu mỗi ngày nhưng UI không hiện tích lũy | 3 |
| Chưa có dự báo lịch ôn | Không có hàm đếm thẻ đến hạn theo ngày tương lai | 3 |
| ~275 chặng tên «Tổng hợp N5 · phần 3» | `roadmap/path.rs::base_label` | 3 |
| Coach chưa trò chuyện được | Chưa có | 4 |
| Ngữ pháp giảng bằng một đoạn văn | `explanation_vi` là chuỗi | 5 |
| «Cần biết trước» chặn cứng lộ trình | `planner::score` chặn khi mẫu trước chưa vững | 5 |
| Phải thêm vào lịch ôn mới làm bài | Trang mẫu chỉ cho làm bài khi mẫu đã trong lịch | 5 |
| Bài đọc là chữ trơn | `Reading.svelte` | 6 |
| Màn Coach lẫn với quản trị AI | `#/ai` gộp cả hai | 6 |

## Đợt 1 · Coach đúng ngữ cảnh và màn Hôm nay

Mục tiêu: ngày thứ hai mở app, Coach biết đó là ngày thứ hai, nhớ hôm qua và giải thích kế hoạch hôm nay.

**Máy chủ**

- `memory`: ngày học đầu tiên; lượt trả lời kèm gợi ý đã dùng. *(xong)*
- `assessment::weak`: «mục cần củng cố» của một buổi hoặc một ngày (sai, xem đáp án, đúng nhờ gợi ý), kèm kỹ năng. *(xong)*
- `coach::evidence`:
  - Thêm sự kiện «ngày thứ N từ khi bắt đầu»; số ngày học chỉ tính từ ngày bắt đầu.
  - Chủ đề «độ đều đặn» chỉ được nhắc khi đã dùng từ 7 ngày; kết quả AI nhắc tới thì bị loại.
  - Thêm sự kiện «mục sai hôm nay», «mục dùng gợi ý hôm nay» cho việc `coach_session`. *(xong: `today_wrong`, `today_hinted`)*
- `coach::brief`:
  - Thẻ AI chỉ làm hero trong đúng ngày nó được viết. Ngày khác: lời chào của ngày (xem dưới), thẻ cũ thành «nhận xét sau buổi gần nhất». *(xong, kể cả thẻ «Nhận xét sau buổi …»; luật tạm «có lượt trả lời mới thì bỏ cả lời AI» đã thay bằng ba lớp, xem «Hoàn thiện đợt 1»)*
  - Lời do code soạn ghép nhiều dữ kiện: kết quả buổi gần nhất, thẻ đến hạn, lỗ hổng, số mục mới theo loại, quyết định và lý do (theo `coach-mau.md`, mẫu 3 và 4).
  - Mỗi thẻ lưu thời điểm tạo, căn cứ và ngày hết hiệu lực. *(xong: cột `day`, nguồn gốc ở migration `0013`; từng lớp hết hiệu lực theo điều kiện riêng)*
- Việc AI mới `coach_daily` (sự kiện «sang ngày mới»): xếp ở lần mở đầu tiên của ngày khi có ít nhất một ngày học trước đó; mỗi ngày một việc. Đầu vào: ngày thứ N, kết quả buổi gần nhất, mục cần củng cố, kế hoạch hôm nay, trí nhớ người học. Chưa xong hoặc lỗi thì hiện lời do code soạn. *(xong)*
- `planner::today`: số mục mới theo loại (từ, chữ Hán, mẫu); `minutes_left` chỉ tính khối bắt buộc; thêm số phút đã học và mục tiêu phút. *(xong)*
- Trạng thái người học: mới (dưới 7 ngày), đang giữ nhịp, gián đoạn, quay lại. Lời và ngưỡng theo trạng thái. *(xong, tách hai chiều: vòng đời và tình trạng học tập, `coach::state`)*

**Giao diện**

- Hero Coach thấp hơn 30–40%; nút «Bắt đầu học · 5 phút» một dòng; màn đầu thấy cả Coach, nút và một phần kế hoạch. *(xong; tối đa 3 chip căn cứ; lời do code soạn vẫn làm hero khi ngắt codex-server)*
- Kế hoạch: bỏ dòng Quick (Quick là nút bắt đầu); «Học mới: 12 thẻ · 4 từ, 2 chữ Hán, 2 mẫu»; «Đã học X/20 phút». *(xong)*
- Thẻ «Tiếp nối từ hôm qua» chỉ hiện khi có mục cần củng cố. *(xong)*
- Lý do chọn bài ba tầng: nhận định, một dòng cho từng mục, chi tiết điểm số trong phần mở rộng. *(xong: `why_summary`, `why` + lý do từng bài, «Chi tiết điểm»)*
- Khu tra Kanji và bản đồ thành phần chuyển sang «Bài học». *(xong)*
- Kiểm ở 320, 360, 390, 430px. *(đã chụp màn Hôm nay ở 320, 360, 390, 430px trên bản sao dữ liệu thật; phần ba lớp, «Nhận xét sau buổi» và lý do ba tầng chưa chụp, để lần kiểm chung sau đợt 6 theo ý sếp)*

**Xong khi**: dữ liệu mẫu «học ngày 1, mở ngày 2» cho ra lời có ngày thứ hai, kết quả hôm qua và số mục mới theo loại; không còn câu về nhịp học thưa; test cho phần luật (ngưỡng 7 ngày, hết hiệu lực theo ngày, `minutes_left`).

### Hoàn thiện đợt 1 (theo nhận xét vòng 2 trong `nhanxet.md`, 11/12/2026)

- Thẻ «Hôm nay» ba lớp: Live Facts (code, tính lúc đọc), AI Insights, AI Strategy. AI không viết con số; một lượt trả lời mới chỉ đổi lớp số liệu. Nhận định về mục sai hết hiệu lực khi các mục đó đã trả lời đúng lại; chiến lược hết hiệu lực khi kế hoạch hoặc mục tiêu không còn hợp. *(xong)*
- Cổng dữ liệu theo loại (Evidence Eligibility): loại nhận định được và chưa được đưa ra, mỗi loại kèm sự kiện làm căn cứ; phần kiểm xét loại và căn cứ; danh sách từ khoá chỉ còn là lớp chặn phụ. *(xong)*
- Trạng thái người học hai chiều: vòng đời (mới bắt đầu, hình thành thói quen, duy trì, quay lại) và tình trạng học tập (đúng nhịp, có thể tăng tốc, quá tải, lỗ hổng, chưa đủ dữ liệu). *(xong)*
- Tách «còn N phút để đạt mục tiêu thời gian» khỏi «còn khoảng N phút để hoàn thành kế hoạch bắt buộc». *(xong)*
- Mỗi lời AI lưu ngữ cảnh, id căn cứ, model, mức suy luận, phiên bản lời nhắc, thời điểm tạo; giao diện chỉ gắn nhãn «Lingora Coach soạn» cho lớp AI thật sự viết. *(xong)*
- Test: kết quả AI đến sau nửa đêm, hai tab mở cùng lúc, đổi mục tiêu trong lúc AI chạy, thử lại sau khi codex-server ngắt, hiệu lực từng lớp; kiểm chất lượng câu chữ (`coach::quality`) cho lời AI và cho mọi lời code soạn. *(đã viết; test của Coach đã chạy, toàn bộ test, Docker Compose và kiểm điện thoại chạy một lần sau đợt 6 theo ý sếp)*

## Đợt 2 · Luồng học biết dạy

Mục tiêu: trả lời sai là lúc được dạy lại, không chỉ là lúc đổi lịch ôn.

- Chế độ tập trung: ẩn thanh thương hiệu khi ôn và Quick trên điện thoại; cuộn về đầu mỗi câu; kiểm bàn phím tiếng Nhật và vùng an toàn iPhone. *(xong: `body.focus` ẩn `.topbar` dưới 768px, `main` chừa `safe-area-inset-top`; ô gõ kana đã có `lang="ja"`, tắt tự sửa)*
- Sai câu chọn nghĩa: hiện một câu ví dụ đã lưu của từ dưới đáp án đúng (mẫu 11). Không gọi AI lúc bấm. *(xong, cả câu gõ cách đọc)*
- Ngữ pháp khi ôn: phản hồi ngắn theo đúng câu vừa làm (mẫu 12); giải thích đầy đủ gập lại. Trường mới `feedback_vi` cho từng bài tập, soạn cùng lúc với bài. *(xong: `feedback_vi` không bắt buộc, khuôn giữ phiên bản 1 để bài đã lưu không bị soạn lại; bài cũ chưa có thì giải thích đầy đủ vẫn mở)*
- Thẻ Kanji: mặt sau có 2–4 từ chứa chữ, ưu tiên từ sếp đang học, ghi cách đọc của chữ trong từng từ khi dữ liệu xác định được. *(xong: `content::kanji_reading` ghép cách đọc của từ với âm On/Kun, có biến âm đục, âm ngắt っ và 々; không ghép được chắc chắn thì không ghi)*
- Rà dữ liệu Hán Việt: chữ nhiều âm hiện âm chính trước; chữ Nhật tạo (働) không hiện âm do AI đoán như dữ liệu đã xác thực. *(xong: âm chính là âm xuất hiện nhiều nhất ở vị trí của chữ trong Hán Việt của các từ chứa nó; âm chỉ có AI điền ghi "AI đoán, chưa có trong dữ liệu gốc")*
- «Đã biết», «Bỏ từ này», «Sửa nghĩa» vào menu ba chấm. *(xong; «Sửa nghĩa» chỉ hiện sau khi trả lời)*
- Màn kết thúc: «Xong buổi học» khi chưa đạt mục tiêu ngày; danh sách mục cần củng cố; nhận xét của Coach khi việc `coach_session` xong (mẫu 6). *(xong: Quick lấy từ `GET /quick/{id}`, Ôn tập từ `GET /weak?since=`; nhận xét là nhận định "sau buổi học" đã lưu, màn kết thúc hỏi lại vài lần, không gọi AI)*
- Ba chế độ rõ ràng: học mới (có hướng dẫn), ôn tập (ngắn), Coach can thiệp (đối chiếu, giảng lại) khi cùng một mục sai ở từ 2 ngày học khác nhau. *(xong: thẻ trong hàng đợi có `mode`; câu can thiệp báo trước và giảng lại sau khi trả lời bằng dữ liệu đã lưu)*
- Vòng đời lỗ hổng (thêm theo nhận xét vòng 3): sai → đã xem đáp án → nhớ lại trong ngày → tự nhớ ở ngày sau → dùng được trong câu; sai mới mở lại. Tính theo từng mục và kỹ năng từ nhật ký trả lời (`assessment::weak::gap_stage`), không thêm bộ nhớ riêng. Nhận định về mục sai chỉ hết hiệu lực khi lỗ hổng tới mức "tự nhớ ở ngày sau"; "Coach can thiệp" chỉ khi lỗ hổng còn mở. *(xong)*

### Sửa theo nhận xét vòng 3 về đợt 2 (11/12/2026)

- 3.1 Vòng đời lỗ hổng: “nhớ lâu” cần ngày học sau **và** ít nhất 8 giờ (`RETENTION_MIN_HOURS`), qua nửa đêm không tính. Tách bằng chứng nhận ra (chọn, ghép) khỏi tự nhớ (gõ, sắp xếp); xem đáp án chỉ là tiếp cận. Vận dụng chỉ tính sau khoảng nghỉ, tách khỏi ghi nhớ. *(xong)*
- 3.2 Dạy lại thích ứng (đổi phương pháp khi giảng lại không hiệu quả theo dữ liệu nhiều lần): để đợt 5 như nhận xét đề nghị.
- 3.3 Cách đọc kanji trong từ: âm biến hiện kèm âm gốc (“ガク → がっ”); cách đọc đặc biệt cả từ (今日, 大人, 明日) không tách, chỉ hiện cách đọc cả từ. *(xong, có test)*
- 3.4 Âm Hán Việt AI đoán không hiện ở chế độ học, chỉ hiện ở chế độ sửa. *(xong)*
- 3.5 Vòng đời can thiệp: vòng 1 giảng lại; vẫn sai ở ngày học sau thì đổi cách giảng (ngữ pháp: cách giải thích thứ hai; kanji: các từ chứa chữ; từ: tách từng chữ Hán); kết thúc khi lỗ hổng tới mức “nhớ lâu” hoặc 14 ngày không còn gặp khó. Cùng tiêu chí sẽ dùng cho vòng kiểm chứng chiến lược. *(xong)*

**Xong khi**: làm một buổi trên khung 360px không bị che; câu sai nào cũng thấy đáp án đúng kèm ví dụ nếu từ có ví dụ; màn kết thúc liệt kê đúng mục sai và mục dùng gợi ý của buổi.

Trạng thái: phần code và test đã xong (test của Coach, `http_api`, test giao diện). Kiểm trên khung 360px, toàn bộ test và Docker Compose chạy một lần sau đợt 6 theo ý sếp.

## Đợt 3 · Lộ trình có con số

Mục tiêu: trả lời «tại sao số này», «giữ nhịp thì sau này được gì», «thêm 1 thì sao» (ý sếp nêu ở vòng 2).

Nhận xét vòng 3 thêm bốn yêu cầu, đã gộp vào các dòng dưới: mô phỏng phải tính chi phí ôn (FSRS, tỉ lệ quên, tốc độ trả lời, ngân sách thời gian); tách lịch đã biết khỏi lịch mô phỏng, có ba kịch bản; Coach giải thích đánh đổi giữa các phương án bằng con số có nguồn; tách bốn chỉ số độ phủ, ghi nhớ, vận dụng, sẵn sàng thi, không gọi ngày học hết là “đạt N2” (JLPT có phần nghe, app chưa có).

- `memory`: dự báo số thẻ đến hạn theo ngày trong 30 ngày tới từ lịch thật của các thẻ. *(xong: “lịch đã biết”, tách khỏi ba kịch bản mô phỏng thuận lợi / thông thường / nhiều lỗi; mô phỏng chạy FSRS từng thẻ với tỉ lệ nhớ và thời gian trả lời thật của sếp, trong ngân sách phút)*
- `planner::roadmap`:
  - Mô phỏng nhận số phút, số từ mới mỗi ngày và số ngày học mỗi tuần tuỳ ý.
  - Trả tích lũy 30/90/180/365 ngày theo loại, chặn ở lượng còn thiếu trong phạm vi mục tiêu.
  - «Thêm 1»: chênh lệch tích lũy và ước lượng số lượt ôn thêm mỗi ngày (mô phỏng FSRS với giả định mỗi lần đều nhớ, ghi rõ giả định).
  - Khoảng đệm 14 ngày gọi là «khoảng đệm dự kiến», không phải bảo đảm.
  - *(xong: `planner::roadmap::forecast`; mô phỏng FSRS thật theo tỉ lệ nhớ của từng kịch bản thay cho giả định “mỗi lần đều nhớ”; giả định ghi trong `assumptions` và hiện ở màn Lộ trình)*
- Điều chỉnh nhịp (đề xuất chờ duyệt; giai đoạn đầu luôn chờ duyệt, chưa có mức tự điều chỉnh): tăng khi tỷ lệ nhớ cao và thời gian ôn còn trong ngân sách qua nhiều buổi; giảm khi thẻ tồn hoặc tỷ lệ nhớ giảm. Ngưỡng nằm một chỗ, có test. *(xong phần tín hiệu tăng / giữ / giảm: `coach::pace::signal`; sếp đổi nhịp bằng nút ở phương án, chưa có đề xuất tự sinh)*
- Tư vấn khi chậm (mẫu 9): ba lựa chọn kèm số. *(xong: ba phương án nhịp, việc AI `coach_pace` mỗi tuần một lần so sánh đánh đổi; không có AI thì code soạn lời bằng cùng bảng số)*
- Unit do AI đề xuất (điều chỉnh 11/12/2026): việc `path_units` nhận các mục code đã chọn, AI đề xuất cách nhóm thành Unit, thứ tự trong Unit, tên và năng lực đạt được. Code kiểm: đúng tập mục đã chọn, mỗi mục đúng một lần, không phá liên kết tiên quyết, cỡ Unit trong giới hạn; sai thì dùng cách chia của code. Đổi thứ tự giữa các Unit hay phạm vi lộ trình vẫn chờ sếp duyệt. Tiến độ node chia bốn trạng thái: đã học, đang củng cố, đã vững, đã vận dụng. *(xong ở đợt 3b: `planner::units`, việc AI `path_units`; Coach nhóm cửa sổ vài ngày học tới, code kiểm và giữ thứ tự giữa các Unit; bốn trạng thái có thể giao nhau, Unit không khoá sếp)*
- Cột mốc nhiều tầng (nỗ lực, thói quen, kiến thức, năng lực), không quy thành điểm. *(chưa làm: nhận xét vòng 4 dồn đợt 3b vào Unit và bốn trạng thái; làm khi sếp muốn, trước hoặc cùng đợt 4)*
- Bốn chỉ số tách nhau ở màn Lộ trình: độ phủ, ghi nhớ, vận dụng, sẵn sàng thi (luôn “Chưa đánh giá”). Ngày học hết ghi là “học vững phạm vi”, kèm câu “không phải ngày chắc chắn đỗ”. *(xong)*
- Con số có nguồn (Grounded Numbers, nhận xét vòng 3): ở màn Lộ trình và trong chat, AI được nhắc tới số liệu nhưng chỉ bằng mã tham chiếu (`fact_refs`); code điền con số thật lúc hiển thị và từ chối mã không có. Thẻ Hôm nay vẫn giữ luật "AI không viết chữ số". *(xong ở màn Lộ trình: mã viết dạng `{key}` trong câu; chat dùng lại ở đợt 4)*

**Xong khi**: màn Lộ trình hiện bảng tích lũy và «thêm 1 từ» bằng số của chính sếp; mỗi con số ghi là lượng tiếp cận, không phải lượng đã thuộc; test cho phép tính tích lũy, chặn trần và dự báo lịch ôn.

### Sửa theo nhận xét vòng 4 về đợt 3a (11/12/2026)

- 3.1 Hết thời hạn can thiệp không phải đã khắc phục: thêm trạng thái lỗ hổng `GapStatus` (đang xử lý, chưa kiểm chứng, mở lại, đã củng cố, có bằng chứng vận dụng) trên toàn bộ lịch sử trả lời; nhận định về mục sai không còn coi “lâu không gặp” là xong. Ghi rõ 8 giờ là luật kỹ thuật khởi đầu. *(xong, có test)*
- 3.2 Giảm tải không nhất thiết giảm phút: tín hiệu tách nguyên nhân (thẻ tồn: giữ phút, thẻ ôn trước; nhớ kém: giữ phút, bớt mục mới, xem lại cách học); bỏ phương án giảm phút; mỗi phương án hiện cơ cấu thời gian (phút ôn, phút học mới). *(xong)*
- 3.3 Bộ mô phỏng tách phút cần, phút làm được và thẻ tồn; phần không kịp dồn sang ngày sau, ôn trễ thì dễ quên hơn. *(xong, có test)*
- 3.4 Kiểm lời khuyên theo điều kiện học (chỉ chặn khuyên tăng thời gian khi tín hiệu không cho tăng); lời AI giữ số của đúng lần tính, số hôm nay khác thì ghi rõ. Lớp “đánh giá chất lượng lời tư vấn” để sau. *(xong phần kiểm)*
- 3.5 Độ tin cậy của dự báo: dữ liệu ban đầu / cá nhân hoá (mức “được hiệu chỉnh” chưa có: cần lưu dự báo để đối chiếu). *(xong)*
- 3.6 Đổi chữ thành “Dự kiến hoàn thành phạm vi học và củng cố”, kèm câu không khẳng định sẽ vững hết hay đỗ. *(xong)*
- Mục 4 (Simulator trên màn Lộ trình): bảng “hiện tại / thêm 1 từ / chênh lệch” theo mốc, kèm phút cần hai bên và bước tiếp theo (đổi số phút phải bấm chọn). *(xong)*

Trạng thái: phần code và test đã xong (test thư viện, Coach, `http_api`, `motivation`, test giao diện). Kiểm trên khung 360px, toàn bộ test và Docker Compose chạy một lần sau đợt 6 theo ý sếp.

### Sửa theo nhận xét vòng 5 về đợt 3b (11/12/2026)

- 3.1 Lỗ hổng không tự thành “đã củng cố” theo thời gian: trạng thái tính trên toàn bộ lịch sử, bỏ giới hạn 90 ngày; test thêm mốc 90, 91 và 400 ngày. *(xong)*
- 3.2 Nới luật kiểm lời khuyên nhịp: chỉ chặn khuyên tăng thời gian khi tín hiệu không cho tăng. Coach được khuyên giữ nhịp, bớt mục mới, đổi cách học; trong chat được phân tích phương án sếp hỏi dù không khuyên. *(xong)*
- 3.3 Đúng khuôn chưa chắc có giá trị sư phạm: sau Đợt 6, xem bằng mắt khoảng 10 Unit AI thật (tên, “Sếp có thể…”, lý do) và so Luna Low với Sol Medium. Chưa thêm bộ kiểm ngữ nghĩa.
- 3.4 Ngưỡng 80% “đã vững” là luật khởi đầu của Lingora, chỉ để hiển thị; không vượt điều kiện tiên quyết. *(ghi rõ trong mã và tài liệu)*
- 3.5 Ổn định lộ trình: khoá việc gắn mã mục tiêu nên đổi mục tiêu không dùng nhầm Unit cũ; mục đã học trước khi AI trả về vẫn được tính trạng thái; Unit đã lưu không bị đổi tên hay nhóm lại; cửa sổ AI trả sai không xếp lại (khoá đã dùng), lộ trình giữ bản code dựng. Thêm điểm chuẩn bị Unit khi xong buổi học, không chỉ khi mở Lộ trình. *(xong)*

## Đợt 4 · Chat với Coach và Lingora Science Layer (đã làm, 11/12/2026)

Mục tiêu: sếp hỏi được Coach ở mọi màn mà không phải giải thích lại ngữ cảnh; phương pháp học đang áp dụng hiện đúng chỗ, lấy từ một danh mục duy nhất.

### Chat với Coach

- Luồng: câu hỏi → việc AI `coach_chat_plan` (chọn công cụ, ghi chủ đề, ý định và loại lời đáp) → code chạy công cụ → việc AI `coach_chat_answer` (viết lời đáp bằng mã căn cứ, chọn khối hiển thị) → code kiểm, điền số rồi lưu vào `coach_chat_turn`. Tối đa hai vòng công cụ mỗi câu, mỗi vòng tối đa 4 công cụ.
- 15 công cụ chỉ đọc: `get_learner_profile`, `get_knowledge_gaps`, `get_goal_requirements`, `get_review_forecast`, `simulate_learning_pace`, `estimate_goal_completion`, `get_error_patterns`, `get_learning_methods`, `get_progress_evidence`, `get_next_milestone`, `get_today_plan`, và bốn công cụ kiến thức theo nhận xét vòng 5: `search_knowledge`, `get_item_details`, `get_related_items`, `get_current_unit`. Công cụ chạy trong một SAVEPOINT rồi hoàn tác, nên không thể đổi dữ liệu.
- Hai quyền ghi không phải công cụ: lời đáp có thể kèm một nhận định (`insight`, lưu với sự kiện `chat`, qua cùng phần kiểm của Coach) và một đề xuất (`proposal`). Đề xuất nhịp học chỉ hiện thành thẻ để sếp bấm áp dụng; đề xuất phương pháp vào hàng chờ duyệt có sẵn. Chat không tự đổi mục tiêu, số phút hay lịch ôn.
- Độ dài theo loại lời đáp, không còn trần 120 từ chung (nhận xét A): trả lời nhanh, lời khuyên, chiến lược, giảng giải, so sánh; mỗi loại có khoảng số từ và số câu riêng (`ANSWER_KINDS` trong `ai/chat_schema.rs`).
- Dynamic UI (nhận xét B): công cụ dựng sẵn khối từ số thật; AI chỉ chọn tối đa 3 mã khối. Bộ khối cố định: thẻ số liệu, bảng so sánh, biểu đồ lịch ôn (dùng lại biểu đồ của Lộ trình), thẻ kiến thức, lối sang bộ mô phỏng; giao diện tự thêm thẻ đề xuất, căn cứ và phương pháp. AI không vẽ giao diện.
- Câu hỏi nối tiếp (nhận xét C): mỗi lượt lưu chủ đề, ý định và các phương án đã nêu (`offers`); lượt sau nhận 6 lượt gần nhất nên hiểu “phương án đó”. Coach được phân tích phương án sếp hỏi dù không khuyên chọn (nhận xét 3.2).
- Ngữ cảnh màn: câu hỏi gửi kèm màn đang mở và mục đang xem. Hiện có: mẫu ngữ pháp và chữ Hán đang mở. Chưa có: thẻ đang ôn, bài học, bài đọc.
- Ngoại tuyến và khi AI hỏng: 11 câu gợi ý dựng sẵn được code trả lời bằng số thật, ghi rõ “Lời do app soạn từ số liệu, không qua AI”. Câu tự do khi chưa nối AI nhận lời báo kèm các câu gợi ý. Lời đáp AI sai khuôn được thử lại một lần rồi code trả lời; câu chờ quá 8 phút cũng do code chốt.
- Giới hạn: một câu đang chờ mỗi lúc (409 `chat_busy`), câu hỏi tối đa 400 ký tự, việc chat được ưu tiên trong hàng đợi.
- Model theo loại việc (cài đặt có sẵn, sửa được ở màn Coach): Coach hằng ngày và sau buổi học dùng Luna mức thấp; nhóm Unit, nhịp tuần và bước chọn công cụ dùng Luna mức vừa; lời đáp chat dùng Sol mức vừa. Không có bộ định tuyến AI; phép tính và lời dự phòng nằm ở Rust.
- Giao diện: nút “Hỏi Coach” ở thanh trên cùng và ở đầu màn học; tấm trò chuyện trượt từ dưới lên ở điện thoại, thành cột bên phải ở màn rộng; hàng câu gợi ý theo màn cuộn ngang.

### Lingora Science Layer (từ `phuongphaphocj.md`, phần của đợt 4)

- Danh mục phương pháp duy nhất `server/science/methods.json`: giao diện và máy chủ cùng đọc. Mỗi phương pháp ghi nơi áp dụng (`applicable_to`), ai quyết định (`decided_by`, hiện đều là code), luật áp dụng và câu “vì sao ở đây” theo tình huống. Không thêm nguồn, DOI hay mức bằng chứng mới: 8 phương pháp và nguồn giữ nguyên như màn Khoa học đã có.
- `ScienceIndicator` thay `MethodChip`: tầng 1 là biểu tượng và tên; bấm mới mở tầng 2 (vì sao dùng ở đây); tầng 3 dẫn sang màn Khoa học để xem nguồn và giới hạn. Không tự bật. Chỉ hiện phương pháp code thật sự đang áp dụng ở chỗ đó.
- Cài đặt hiển thị ở màn Khoa học: ẩn, tối giản (mặc định), chi tiết; lưu trên máy.
- Coach dùng danh mục qua công cụ `get_learning_methods`; lời đáp chỉ được gắn mã phương pháp có trong danh mục và đã được công cụ trả về (tối đa 2). Không gọi AI để gán nhãn phương pháp.

### Chưa làm, để lại

- Ngữ cảnh từ thẻ đang ôn, bài học và bài đọc.
- Giữ tiêu điểm bàn phím trong tấm trò chuyện.
- Chỉ báo cho cặp dễ nhầm và mục mới chưa đặt vào màn.
- Phương pháp mới và nguồn mới: chờ kiểm nguồn. Phương pháp do AI chọn cho Unit: thuộc đợt 5 của `phuongphaphocj.md`.
- Chạy chat với codex-server thật: test dùng máy chủ AI giả; lời đáp do code soạn đã thử trên bản sao dữ liệu thật.

### Kiểm sau checkpoint (nhận xét 11/12/2026)

- Công cụ chỉ đọc: test chụp toàn bộ nội dung mọi bảng, lược đồ và `user_version` trước và sau (không chỉ đếm dòng), chạy từng công cụ và từng nhóm bốn công cụ. Ngoài database: module công cụ không đọc ghi tệp, không gọi mạng, không đánh thức hàng đợi AI.
- Vòng hai: chính bước viết lời đáp (Sol) xin thêm công cụ; không quay lại bước chọn công cụ (Luna). Có test kiểm thứ tự việc và model của từng bước.
- Độ trễ: mỗi lượt chat trả `timing` (thời gian, model, mức suy luận của bước chọn công cụ và từng vòng viết lời đáp) và `tools` (công cụ theo vòng). Chưa có số thật; tối ưu “Fast Path” chỉ bàn sau khi đo trên codex-server thật.
- Đề xuất → duyệt → thực thi: lời đáp không đổi gì; sếp bấm mới đổi. Thẻ đề xuất đọc lại trạng thái mỗi lần tải (nhịp: `applied` khi mục tiêu đã đúng số phút; phương pháp: theo `coach_proposal`), nên tải lại trang không hiện lại nút đã bấm. Áp dụng nhịp từ chat ghi lý do “sếp đồng ý đề xuất của Coach trong chat” trong lịch sử mục tiêu.
- ScienceIndicator: Coach chỉ được gắn phương pháp có dấu vết áp dụng với sếp (`coach::methods::applied`: có lượt trả lời, có buổi Lingora Quick, có mục tiêu, có lượt mở gợi ý, có bước đối chiếu cặp dễ nhầm). Thẻ Hôm nay hiện phương pháp của việc mà nút chính mở (gói 5 phút hay ôn thẻ).
- Bộ tình huống nghiệm thu với codex-server thật: `scripts/coach-chat-cases.json` (24 tình huống, gồm năm câu của mẫu 15, 12 tình huống “Coach Real-world Benchmark” của `case.md`, câu nối tiếp, phân tích phương án không khuyên, câu kiến thức, câu cần vòng hai, không hứa thi đỗ). Chạy `node scripts/coach-chat-cases.mjs --api http://127.0.0.1:16281 --out báo-cáo.json` trên bản xem thử, không chạy trên `data/` thật. Script in độ trễ p50/p90 của từng bước.

**Xong khi** (đã đạt trong test): năm câu hỏi của mẫu 15 được trả lời bằng số thật, có căn cứ; ngắt codex-server vẫn có lời đáp do code soạn; có test cho phần kiểm lời đáp và từng công cụ. Chạy `docker compose up` và bộ test đầy đủ để sau đợt 6 theo lời sếp.

## Đợt 5 · Grammar Studio (từ `nguphapnhanxet.md`)

Nhận xét chấm thấp nhất: tính trực quan 3,5; cảm giác học cùng AI 4; phương pháp sư phạm 4,5. Kho dữ liệu, tìm kiếm, sửa tay được chấm 8–9 và giữ nguyên.

**5a · Sửa cơ chế (làm trước, ít rủi ro)**

- Loại liên kết: thêm `recommended_before`, `related`, `extension`; `personal_confusion` suy từ lỗi thật. Chỉ `prerequisite` do sếp xác nhận mới chặn lộ trình; liên kết AI đề xuất mặc định là `recommended_before` (cảnh báo, không chặn). Migration chuyển liên kết `prerequisite` có origin `ai` sang loại mới.
- Tách «Học ngay» khỏi «Thêm vào lịch ôn»: làm bài ở trang mẫu không cần thẻ; lượt làm thử ghi riêng, không vào lịch FSRS.
- Tách chế độ học và chế độ sửa: «Soạn lại», thêm liên kết tay, nhãn nguồn vào chế độ sửa. «Dịch tất cả» và tiến độ dịch chuyển sang trang quản trị AI.
- Bài tập đang chờ soạn: hiện trạng thái và tự cập nhật.

**5b · Bài giảng có cấu trúc**

- Trước khi soạn hàng loạt: so sánh Luna Low, Luna Medium và Sol Medium (kèm Pedagogy Skills) trên cùng một bộ mẫu cố định (vài mẫu mỗi nhóm: trao nhận, điều kiện, sắc thái gần nghĩa). Chấm bằng phần kiểm của code (tỷ lệ qua khuôn, ví dụ chứa đúng mẫu) và sếp đọc; ghi thời gian xử lý và chi phí. Chọn model theo kết quả rồi mới soạn hàng loạt.
- Việc AI `grammar_lesson` trả các khối thay cho một chuỗi; `explanation_vi` cũ giữ làm dự phòng và vẫn sửa tay được.
- Bộ khối đợt đầu (mỗi khối một khuôn, một phần kiểm, một component):

| Khối | Dùng cho |
| --- | --- |
| `core` | Ý cốt lõi một câu |
| `formula` | Công thức ghép |
| `examples` | 2–4 ví dụ theo trường hợp dùng, có tách thành phần câu |
| `comparison` | Bảng so sánh mẫu gần nghĩa (chỉ mẫu có trong kho) |
| `pitfall` | Lỗi dễ mắc |
| `direction` | Sơ đồ hướng trao nhận, di chuyển |
| `timeline` | Thứ tự, thời điểm |
| `logic` | Nguyên nhân, điều kiện, kết quả |
| `conjugation` | Bảng chia thể |

- AI chọn 3–6 khối theo bản chất của mẫu; code kiểm: ví dụ chứa đúng mẫu, mẫu so sánh có trong kho, không có khối lạ.
- Soạn lười như hiện tại (mở mẫu hoặc mẫu sắp học mới soạn), ưu tiên mẫu sắp tới trong lộ trình.
- Văn mẫu: `coach-mau.md`, mẫu 14.

**5c · Học theo hệ thống**

- Hai chế độ ở màn Ngữ pháp: tra cứu theo JLPT (như hiện tại) và học theo nhóm chức năng (trợ từ, chia thể, thời gian, nguyên nhân, điều kiện, quan điểm…). Nhóm là danh sách cố định; AI gắn mẫu vào nhóm như `topic_tag`; một mẫu thuộc được nhiều nhóm.
- Các cách dùng của cùng một trợ từ (に có 5 thẻ) hiện chung một cụm.

**5d · Dạng bài mới (cần sếp duyệt từng dạng)**

- Ứng viên: sửa câu sai, chia thể, chọn tình huống phù hợp sắc thái. Chấm được bằng đáp án đã lưu.
- Dịch Việt–Nhật, tự đặt câu, hội thoại: cần AI chấm, để sau đợt 4.

- Thước đo khi so model và khi duyệt lời Coach (nhận xét vòng 3): phần kiểm tốt không làm Coach thông minh. Lời có giá trị là lời gọi tên mục, kỹ năng và cách làm cụ thể ("以上 đã đúng lại nhưng chưa tự nhớ ở ngày sau: ngày mai gặp lại trong câu điền"), không phải lời chung chung qua được phần kiểm.

### Đã làm (11/12/2026, chưa nghiệm thu với codex-server thật)

- 5a:
  - Migration `0015_grammar_studio.sql`:
    - chuyển liên kết `prerequisite` có origin `ai` sang `recommended_before`, nhớ cả liên kết sếp đã gỡ;
    - thêm `personal_confusion` từ lỗi thật;
    - dựng lại bảng `exercise` cho ba dạng mới;
    - thêm bảng `practice_attempt`.
  - `POST /grammar/{id}/learn` chỉ xếp việc soạn, không tạo thẻ. `POST /grammar/{id}/practice` chấm bằng đáp án đã lưu và ghi lượt làm thử; không thẻ, không lượt ôn, không gọi AI.
  - Trang mẫu có hai chế độ Học / Soạn sửa; nhãn nguồn, «Gỡ», «Soạn lại», thêm liên kết và sửa nhóm chỉ ở chế độ Soạn sửa.
  - «Dịch tất cả» và «Gắn nhóm» chuyển sang màn Coach, khối «Soạn hàng loạt cho Ngữ pháp».
- 5b:
  - Việc `grammar_lesson` v1, khuôn và phần kiểm ở `server/src/ai/lesson_schema.rs`.
  - Pedagogy Skills nằm chung tệp với Learning Method Registry (`server/science/methods.json`, mục `teaching_skills`). AI chọn đúng một cách dạy theo bản chất mẫu; cách dạy nào cũng có «khối chính» mà code bắt buộc.
  - Mỗi trường có giới hạn ký tự riêng (ý cốt lõi ≤ 120, câu ví dụ ≤ 60…) để không thành đoạn văn dài.
  - Lưu vào trường `lesson` (origin `ai`, không ghi đè bản sửa tay). `explanation_vi` giữ làm bản dự phòng: trang hiện nó khi chưa có bài giảng.
  - ScienceIndicator lấy phương pháp do code suy từ khối thật có trong bài: ví dụ → học qua ví dụ phân tích; so sánh → học qua so sánh; sơ đồ hướng, dòng thời gian, logic, bảng chia → học bằng hình và chữ. Ba nguồn đã tra Crossref và doi.org.
  - Coach đổi cách dạy: sai cùng nhóm lỗi đủ `REEXPLAIN_AFTER` lần trên mẫu đã có bài giảng thì xếp việc «cách giảng khác» (`item:{id}:alt`). Việc này cấm dùng lại cách dạy cũ và lưu vào `lesson_alt`; trang hiện cách khác trước. Mẫu chưa có bài giảng vẫn giảng lại bằng chữ như cũ. Mỗi sự kiện một việc AI.
- 5c:
  - Hai mươi nhóm chức năng cố định (`content::grammar::GROUPS`).
  - Bài giảng gắn nhóm. Việc `grammar_group` gắn nhóm theo lô 30 mẫu, chỉ khi sếp bấm. Sếp sửa nhóm tay thì AI không ghi đè.
  - Danh sách có hai cách xem: «Theo cấp» và «Theo nhóm». Các mẫu cùng phần lõi (に) gom một cụm.
- 5d: ba dạng bài mới, chấm bằng đáp án đã lưu, có gợi ý trong thang gợi ý và dựng ở cả thẻ ôn lẫn trang mẫu:
  - `correction`: chạm mảnh sai rồi gõ cách sửa;
  - `conjugation`: gõ dạng đã chia;
  - `situation`: chọn tình huống.
- Benchmark: bộ mẫu cố định `server/tests/fixtures/ai_probe/grammar_lesson.json` gồm trao nhận, điều kiện, sắc thái gần nghĩa, trợ từ, chia thể, thời gian và một ca «cách giảng khác». Chạy cùng một bộ cho ba model rồi đọc tệp `--out`:

  ```sh
  cargo run --bin ai_probe -- --url http://127.0.0.1:15600/chat --host-header codex-server.localhost \
      --kinds grammar_lesson --model gpt-6-luna --reasoning low --out /tmp/lesson-luna-low.jsonl
  # lặp lại với --model gpt-6-luna --reasoning medium và --model gpt-6.2-sol --reasoning medium
  ```

  Đã chạy với codex-server thật ngày 11/12/2026, 7 mẫu mỗi model, song song 2:

  | Model | Vòng 1 (luật kiểm cũ) | Vòng 2 (luật kiểm đã sửa) | Thời gian trung bình / lớn nhất |
  | --- | --- | --- | --- |
  | gpt-6-luna low | 1/7 | 7/7 | 34 / 40 giây |
  | gpt-6-luna medium | 1/7 | 5/7 (một 504, một mẫu vừa «liên quan» vừa «mở rộng») | 30 / 40 giây |
  | gpt-6-sol medium | 4/7 | 7/7 | 33 / 43 giây |
  | gpt-6.2-sol medium | — | 0/7: codex-server trả 502 «Codex turn failed. Check login and model availability», gọi thẳng bằng curl cũng vậy | — |

  - Vòng 1 trượt chủ yếu do luật kiểm, không do bài: giới hạn độ dài sát quá mà lời nhắc không ghi, kiểm mẫu không nhận biến âm (読んであげる) và tên thể (〜て形), ghép thành phần không bỏ qua dấu câu. Đã sửa cả ba, ghi giới hạn vào lời nhắc; mẫu nằm ở cả «liên quan» lẫn «mở rộng» thì code giữ ở «mở rộng» thay vì bỏ bài.
  - Cả ba model chọn cách giảng theo bản chất kiến thức: てあげる → sơ đồ hướng, たら và わけにはいかない → logic, で → phân tích câu, て形 → bảng chia thể, たところ → dòng thời gian; ca «cách giảng khác» bỏ sơ đồ hướng.
  - Chất lượng: Sol tốt hơn rõ ở chỗ dễ sai (bảng thể て đủ う・つ・る → って, す → して và lỗi 行いて; Luna low thiếu nhóm って; Luna medium trộn たところ «vừa xong» với たところ «khi làm thì»). Thời gian ba model gần như nhau.
  - Đề xuất: soạn bài giảng bằng Sol medium (`gpt-6.2-sol` khi codex-server gọi được, tạm thời `gpt-6-sol`), chờ sếp chọn. Mã 504 sau khoảng 30 giây là codex-server trả; hàng đợi tự thử lại.
  - Cho tới khi sếp chọn model: bài giảng chỉ soạn khi sếp bấm «Bắt đầu học» hay «Soạn lại» trên một mẫu, không soạn trước hàng loạt.
- Chưa làm:
  - ưu tiên soạn trước bài giảng cho mẫu sắp tới trong lộ trình (chờ benchmark);
  - chấm câu tự do bằng AI (để sau);
  - đổi nhịp học vẫn cần sếp duyệt như cũ.

### Sửa theo nhận xét về đợt 5 (11/12/2026, `nhanxet.md` mục 3)

- 3.1 Một mẫu không bị ép một cách giảng: cách dạy là phương pháp chính, không loại trừ. Phần kiểm chỉ đòi khối chính của cách dạy đã chọn, các khối khác trong bộ 9 khối vẫn được thêm; lời nhắc nói rõ (〜たら vừa dòng thời gian vừa logic điều kiện). Test `a_lesson_may_mix_blocks_of_two_skills`.
- 3.2 Làm thử không đổi FSRS nhưng là bằng chứng năng lực: lượt làm thử đi vào Knowledge Radar (mục dưới). Làm thử một mình không bao giờ xác nhận «đã biết»: làm thử ngay sau khi đọc bài giảng là đang học trong app, cần thêm một câu thăm dò ở buổi sau.
- 3.4 ScienceIndicator theo hoạt động: ở bài giảng, phương pháp suy từ khối thật có trong bài (hiện khi bài hiện). Phần Coach kể «phương pháp đã áp dụng với sếp» tính mẫu sếp đã bấm «Bắt đầu học» (bảng `lesson_open`) hoặc đã làm thử, không tính việc chỉ có thẻ ôn.
- 3.5 Kiểm ví dụ nhận dạng chia của đuôi mẫu: たい → 食べたくない, 食べたかった; そうだ → おいしそうです, おいしそうな; わけにはいかない → いかなかった; ている → しています, 降っていた; て/た → で/だ khi biến âm; tên thể («て形») tìm phần kana. Test trong `ai::lesson_schema`.
- Model soạn bài giảng: Sol medium (migration `0016`, `gpt-6-sol` cho tới khi codex-server gọi được `gpt-6.2-sol`).

**Xong khi**: mở あげる・くれる・もらう thấy sơ đồ hướng thay cho đoạn văn; mở ～わけにはいかない thấy bảng so sánh; làm bài được khi chưa thêm vào lịch ôn; mẫu có liên kết AI đề xuất vẫn được lộ trình chọn; test cho khuôn từng khối và luật chặn.

## Đợt 6 · Reading Studio và tách quản trị AI

- Bài đọc: bật tắt furigana, bấm từ để tra, tô từ đang học, dịch từng câu, dẫn chứng đáp án sau khi nộp. Khuôn `reading_passage` thêm tách thành phần và câu dẫn chứng; bài cũ vẫn dùng được.
- Hai chế độ: học (được tra) và luyện thi (không tra, tính giờ).
- Tách `#/ai`: «Lingora Coach» cho người học (hiểu gì về sếp, chiến lược, đề xuất, trò chuyện) và «Quản trị AI» trong phần nâng cao (hàng đợi, model, mức suy luận, dịch hàng loạt). Thêm số lần soạn lại và thời gian xử lý trung vị theo loại việc.

### Đã làm (11/12/2026, chưa nghiệm thu trên điện thoại)

- Khuôn `reading_passage` lên v2 (cả `progress_evidence`, cùng khuôn):
  - đoạn văn trả theo từng câu: câu tiếng Nhật, bản dịch, các từ (dạng trong câu, dạng từ điển, cách đọc);
  - mỗi câu hỏi có một câu dẫn chứng (`evidence`).
- Phần kiểm ở máy chủ:
  - các câu ghép lại phải đúng đoạn văn (bài trích tài liệu: đúng nguyên văn đoạn trích);
  - câu dẫn chứng phải nằm trong bài;
  - từ không khớp câu hoặc cách đọc không phải kana thì bỏ riêng từ đó, không bỏ cả bài.
- Bài cũ (khuôn v1) vẫn đọc và làm được; giao diện ẩn furigana, tra từ, dịch từng câu và câu dẫn chứng.
- Migration `0017`: cột `reading_passage.sentences`, `reading_question.evidence`; `ai_job.regenerations`, `ai_job.total_attempts`.
- Màn Đọc hiểu:
  - chế độ Học: bật tắt furigana (chỉ ghi trên chữ Hán, bỏ okurigana), chạm từ để tra nghĩa đã lưu trong kho (không gọi AI), dịch từng câu;
  - tô từ và mẫu ngữ pháp sếp đang học (mục bài này dùng) hoặc đã học (có thẻ ôn), mẫu dẫn sang trang ngữ pháp;
  - chế độ Luyện thi: không furigana, không tra, không dịch, có đồng hồ; nộp xong xem lại đầy đủ;
  - sau khi nộp, mỗi câu hỏi chỉ câu dẫn chứng, câu đó được tô trong đoạn văn.
- Tách `#/ai`:
  - màn Lingora Coach chỉ còn phần người học, cuối trang có thẻ dẫn sang Quản trị AI kèm tình trạng kết nối;
  - màn Quản trị AI (`#/ai-admin`, đường dẫn cũ `#/ai/failed` mở màn này): kết nối, việc đang chuẩn bị, soạn hàng loạt cho Ngữ pháp, hàng đợi, mô hình AI, cấu hình máy chủ;
  - bảng theo loại việc do máy chủ tính (`GET /api/ai/stats`): xong, lỗi, số lần soạn lại, số lần thử lại, thời gian xử lý trung vị.
- Chạy thử với codex-server thật (`ai_probe --kinds reading_passage,progress_evidence`, `gpt-6-luna` low): 4/4 qua kiểm khuôn v2, 24–32 giây mỗi bài; tách câu, từ và câu dẫn chứng đúng chỗ.
- Bài đọc vẫn nối với kiến thức đã học như trước: bài "từ mục đã học" dùng mục sếp đang học; nay thêm tô mục đó và mẫu ngữ pháp đã học trong bài.

## Về sau · Vòng kiểm chứng chiến lược

Theo nhận xét vòng 3: mỗi chiến lược Coach đề xuất đi qua năm bước quan sát → giả thuyết → can thiệp → kiểm chứng → kết luận. Code thu số liệu trước và sau thời gian áp dụng (tỷ lệ nhớ, số lỗ hổng còn mở, thời gian ôn); AI đọc kết quả, kết luận giữ, chỉnh hay bỏ. Dựa trên việc "Coach nhớ đề xuất và đánh giá lại" đã có; làm sau đợt 4, khi đủ vài tuần dữ liệu.

## Knowledge Radar MVP (trước khi merge, `nhanxet.md` mục 5 và `radaridea.md`)

Nhận ra kiến thức sếp đã có mà app chưa dạy (học ngoài, học cùng bạn), kiểm chứng nhẹ rồi để lộ trình tự rút phần học lại. Chạy hoàn toàn bằng code và dữ liệu đã lưu; AI chỉ dùng khi sếp kể qua Chat. Không xây Learner Memory Engine mới: Radar đổ bằng chứng vào trạng thái «biết từ trước» và câu dò sẵn có (Mốc 5).

| Chức năng | Làm thế nào |
| --- | --- |
| Câu thăm dò kiến thức chưa học | Mỗi buổi «Ôn tập» xen khoảng 5% số thẻ (1–2 câu) câu chọn đáp án dựng từ dữ liệu đã lưu (`probe.purpose = explore`). Thứ tự: mục sếp kể, mục đã đúng một ngày, mục ở các Unit sắp tới (bỏ phần sẽ học trong 2 ngày). Sai không tính là lỗi, không thành lỗ hổng, không vào lịch học; 30 ngày sau mới hỏi lại. 5% là đề xuất thử nghiệm ban đầu. |
| Phát hiện kết quả tốt ngoài dự kiến | 14 ngày gần nhất có ít nhất 4 câu thăm dò và đúng từ 70% (đoán bừa chỉ khoảng 25%). |
| Tận dụng làm thử ngữ pháp | Một ngày tính là đúng khi lượt đầu của ít nhất hai bài khác nhau đều đúng; có lượt đầu sai là ngày sai. |
| Ghi nhận học bên ngoài qua chat | Trường `external` của lời đáp: mã mục phải có trong kết quả công cụ của lượt đó (AI không bịa mã), lời kể 5–120 ký tự; code ghi `radar_claim` «chưa kiểm chứng». Lời kể chỉ đẩy mục lên đầu hàng thăm dò. Công cụ chỉ đọc `get_knowledge_radar`; câu gợi ý dựng sẵn «Tôi có tiến bộ nào ngoài lộ trình không?» code tự trả lời khi codex-server ngắt. |
| Kiểm chứng qua các buổi sau | Dùng chung luật bằng chứng với bộ tính lỗ hổng (`assessment::weak`): lượt có gợi ý không tính là đúng; nhận diện (chọn đáp án, ghép cặp) khác tự nhớ (gõ, sắp xếp); hai lần đúng chỉ tính là hai khi cách nhau ít nhất 8 giờ thật (23:59 rồi 00:01 là một lần). Xác nhận khi kể từ lần sai gần nhất đúng ở ít nhất 2 lần như vậy nếu có bằng chứng tự nhớ, 3 lần nếu chỉ nhận diện (đoán trúng hai câu bốn phương án còn khoảng 6%), trong đó có ít nhất một câu thăm dò. Theo từng mục, không bao giờ theo cả Unit hay cả cấp. |
| Tách giai đoạn học | `radar::Stage`: chưa gặp, mới mở bài giảng, đã tiếp cận (làm thử hay câu thăm dò), đã tự nhớ được (đúng dạng tự nhớ sau 8 giờ kể từ lần gặp đầu), đang học, biết từ trước, thành thạo. Chỉ biết từ trước và thành thạo làm lộ trình bỏ phần học mới; mở bài hay làm thử không bao giờ đủ. |
| Mở lại khi có lỗi mới | Mục Radar đã xác nhận mà câu dò lại sai hoặc làm thử sai thì về lịch học (`probe::reopen_item`: thẻ đến hạn ngay, ghi lý do), `radar_confirm.reopened_at` được ghi, bảng Radar có nhóm «Sai lại sau khi xác nhận». Mục sếp tự đánh dấu hay đúng ở bài dò đầu vào giữ luật cũ (chỉ câu dò lại mở). |
| Tự giảm ưu tiên kiến thức đã xác nhận | Mục thành «biết từ trước»: lộ trình bỏ phần học mới. Không tạo thẻ, không ghi lịch sử ôn giả. Câu dò «đã biết» hỏi lại sau 30 ngày; sai thì mục về lịch học như cũ. |
| Tính lại dự báo lộ trình | Lúc xác nhận, code tính ngày dự kiến ngay trước và ngay sau khi đánh dấu bằng chính simulator lộ trình, trong cùng giao dịch, lưu kèm (`radar_confirm`). Số ngày rút ngắn của thông báo là tổng các chênh lệch đó (`radar::days_saved`), nên không lẫn với việc sếp học thêm hay đổi nhịp giữa hai lần xác nhận. Không có chênh lệch thì thông báo không nói gì về lộ trình. |
| Coach thông báo phát hiện tiến bộ | Thẻ trên màn Hôm nay khi có ít nhất 3 mục mới xác nhận chưa báo, hoặc có tín hiệu thăm dò mà chưa đóng trong 14 ngày. Lời do code soạn: số câu, số mục, và chỉ khi simulator tính ra chênh lệch thì số ngày sớm lên cùng ngày dự kiến mới; chỉ hỏi «Gần đây sếp có học thêm ở đâu không?», không đoán sếp học ở đâu. Màn Lộ trình có bảng Radar (đã xác nhận, chờ thêm bằng chứng, sếp kể). |

Để sau (theo bảng phạm vi): tự phân tích video YouTube, IRT và Bayesian Knowledge Tracing, đánh giá lại toàn bộ trình độ, các tình huống đời sống khác. Rút gọn cả một Unit, bỏ cả cấp JLPT, đổi mục tiêu vẫn cần sếp duyệt như cũ.

Bảng mới (migration `0018`): `probe.purpose`, `radar_claim`, `radar_confirm`, `radar_notice`, `lesson_open`. Code: `planner::radar`, `planner::probe` (câu thăm dò), `assessment::practice::attempts`. Test: `server/tests/radar.rs`, `grammar_studio.rs` (làm thử và `/api/radar`), `ai::chat_schema` (`external`).

## Experience Refinement (`nhanxet.md` 11/12/2026, sau Knowledge Radar)

Không thêm tính năng lớn (phạm vi 2.0 đã chốt); chỉ sửa chỗ số liệu lệch nhau và cách giao diện truyền tải.

| Mức | Vấn đề | Cách sửa |
| --- | --- | --- |
| P0 | Hôm nay báo xong kế hoạch dù còn thẻ bắt buộc | `Today.plan_done`, `required_done`/`required_total` (`planner::today::required_progress`) tính trực tiếp từ khối bắt buộc, không dùng mức “đạt mục tiêu” của ngày (mức đó vẫn giữ cả ngày theo ticket 45). Hero thêm trạng thái “Sắp xong kế hoạch hôm nay rồi!” khi đạt mục tiêu thời gian mà còn thẻ đến hạn; kế hoạch tách “Phần bắt buộc k/n” và “Học thêm · không bắt buộc”. |
| P0 | Số phút Coach và Hôm nay khác nhau | Lời Coach nói “đã xong buổi học ngắn” (Lingora Quick), Hôm nay nói “sếp đã học N phút”; không còn câu “đã xong 5 phút” cạnh 13 phút. |
| P0 | Bài điền chỗ trống nhận へ cho bài luyện ～に | `assessment::answer_on_target`: câu đúng mà không chứa đáp án mẫu (hay đáp án sếp thêm tay) là đúng nhưng **không phải bằng chứng cho mẫu đang luyện**. Lượt ôn hạ về “Khó” (thẻ sớm gặp lại); lượt làm thử ghi `practice_attempt.off_target` (migration `0019`) và không vào bằng chứng của Radar. Giao diện: “Câu của sếp đúng! Bài này đang luyện …”. |
| P1 | Coach hiểu nhầm “đã học gì” thành “còn gì” | Công cụ chỉ đọc mới `get_today_log` (phút, mục mới theo loại, thẻ đã ôn, lỗ hổng đã luyện, bài đọc); câu gợi ý dựng sẵn “Hôm nay mình đã học được gì?” đứng đầu ở Hôm nay; lời nhắc tách “đã học” và “còn lại”. |
| P1 | Kết luận “thêm 1 từ” trái với bảng | Câu tính từ chênh lệch theo từng loại ở mốc cuối: có thêm từ nhưng bớt mẫu và chữ Hán thì nói rõ đánh đổi. |
| P1 | Chiến lược không đổi theo trạng thái trong ngày | `PlanCounts.new_cards_done`; chiến lược “củng cố trước”, “ôn trước”, “quan sát” hết hiệu lực khi sếp đã học mục mới hôm nay. |
| P1 | “Vận dụng 100%” trên mẫu quá nhỏ | Chỉ số có `value` (vận dụng ghi “a/b mẫu”) và `early` (dưới 10 mẫu, dưới 50 thẻ): “Chưa đủ dữ liệu đánh giá rộng”; ghi nhớ đổi nhãn “Ghi nhớ · phần đã đo”. |
| P2 | Màn Lộ trình thiếu thứ bậc | Thẻ chiến lược ở đầu màn (ngày thi, ngày dự kiến, lệch bao nhiêu ngày, nhận định do code soạn, độ tin cậy `Roadmap.confidence`); câu kết luận trên biểu đồ tải (`loadVerdict`); trạng thái Unit (`Path.units_status`: lộ trình cơ bản, Coach đang tổ chức, Unit do Coach nhóm, chưa thành thì về cơ bản); nhãn “Kế hoạch ngày học tới” khác “Nhịp trung bình mỗi ngày học”; ngày ở lịch sử bản lộ trình là số chụp lúc lập bản. |
| P2 | Chat hẹp, giống bảng báo cáo | Máy tính rộng 400–480px, nền sáng; tách ba lớp: bong bóng lời Coach, thẻ số liệu, căn cứ. |
| P2 | Radar dài khi chưa có phát hiện | Thu về một thẻ “Đang thăm dò năng lực của sếp”; có phát hiện mới mở bảng đầy đủ. |

Để sau: “Science Layer rõ hơn nhưng tối giản” (nhận xét chưa nêu cụ thể chỗ nào; chờ sếp chỉ màn).

## Daily Classroom, vòng 1 (`nhanxet.md` 11/12/2026: “dạy trước khi kiểm tra”)

Sếp yêu cầu làm tiếp sau khi phạm vi 2.0 đã chốt. Không viết lại FSRS, lộ trình hay Coach: thêm một lớp điều phối buổi học phía trên, chạy hoàn toàn bằng code và nội dung đã lưu (không thêm lời gọi AI, không thêm bảng).

| Mức | Việc | Cách làm |
| --- | --- | --- |
| P0 | Giới thiệu kiến thức mới trước khi hỏi | Thẻ `mode = new` ở đầu hàng đợi được gom thành lô tối đa 4 mục cùng loại (`web/src/lesson-intro.js`, `ReviewSession.intro`); mỗi mục một trang “Kiến thức mới” (`LessonIntro.svelte`): từ có cách đọc, nghĩa, câu ví dụ; chữ Hán có âm Hán Việt đã xác thực, nghĩa, On/Kun, “Ghi nhớ qua từ vựng” và lưu ý nhiều cách đọc; ngữ pháp có bài giảng có cấu trúc đã lưu (`QueueCard.lesson`) hoặc giải thích đã lưu. Hết lô mới luyện; giờ trả lời tính từ lúc thấy câu hỏi. “Sếp biết rồi? Kiểm tra luôn” bỏ phần giới thiệu. Mỗi mục giới thiệu một lần trong buổi. Áp dụng cho cả Ôn tập lẫn Lingora Quick. |
| P0 | Coach can thiệp đúng kỹ năng đang yếu | `assessment::weak::trouble_on`: câu “Coach can thiệp” chỉ gắn vào thẻ của đúng kỹ năng gặp khó (yếu cách đọc thì thẻ “hiểu nghĩa” của cùng mục là câu ôn thường). |
| P0 | Giáo trình cụ thể trên Hôm nay | Thẻ “Giáo trình hôm nay” liệt kê mục mới theo loại kèm cách đọc, nghĩa (`curriculumOf` từ `today.picks`); chạm chữ Hán hay mẫu để xem trước. |
| P1 | Tách bài học khỏi ôn nhanh | Hero “Bài học hôm nay”: “Hôm nay mình học mẫu …”, nút chính “Bắt đầu bài học hôm nay · khoảng N phút” (màn Ôn tập, có giới thiệu), nút phụ “Chỉ có 5 phút? Ôn nhanh” (Lingora Quick). Không có mục mới thì giữ lời mời 5 phút cũ. Đầu lượt ghi giai đoạn: “Ôn lại”, “Kiến thức mới · …”, “Luyện kiến thức mới · …”, “Củng cố cùng Coach”. |
| P1 | Tổng kết kiến thức thay cho chỉ thống kê | Màn kết thúc: “Kiến thức mới hôm nay” theo loại (từ sổ ghi của phiên), “Tiến bộ quan sát được” (câu can thiệp tự làm đúng, không gợi ý; ghi rõ còn chờ kiểm chứng sau khoảng nghỉ), “Cần củng cố tiếp”, rồi mới tới số phút và số thẻ. Không có gì mới thì không tạo lời khen. |
| P2 | Bằng chứng tiến bộ | Sai rồi nhớ lại ngay trong ngày: “Đã nhớ lại được … Chờ kiểm chứng khả năng ghi nhớ sau khoảng nghỉ”. Kỳ 7 ngày khi mới dùng 2 ngày ghi “2/2 ngày” (`HeroPeriod.span_days`). Tổng kết tuần không còn “0 ngày, 0 lượt” khi tuần trước chưa có buổi nào. |

Chưa làm ở vòng này (cần bàn tiếp): bài đọc kết nối kiến thức trong ngày (cần lời gọi AI theo sự kiện và khuôn mới), bài tập “có hướng dẫn” riêng cho mục mới (thêm dạng bài phải thêm khuôn và phần kiểm), animation chuyển giai đoạn, danh sách 23 kiến thức theo kỹ năng ở màn Tiến bộ, thêm phương pháp vào Science Layer (phải tra nguồn trước).

## Daily Classroom vòng 2 · đợt A và B (`nhanxet.md` 12/12/2026, sếp duyệt)

Nội dung `nhanxet.md` đã chuyển vào mục này và tệp được làm trống (bản cũ còn trong lịch sử git). Đã làm:

| Mức | Việc | Cách làm |
| --- | --- | --- |
| P0 | Hôm nay vẫn mời “Bắt đầu học · 5 phút” khi có mục mới | `coach::brief::action_for`: còn thẻ mới thì nút chính là “Bắt đầu bài học hôm nay” (`#/review`), lời số liệu sống mời vào bài học; thẻ Coach trên Hôm nay dùng nút của hero và thêm “Chỉ có 5 phút? Ôn nhanh ›”. |
| P0 | Huy hiệu 21 thẻ khác 5 thẻ đến hạn | `Summary.due_review`: thẻ đến hạn đã học (hoặc nằm trong lỗ hổng mục tiêu), không tính thẻ mới; huy hiệu tab Ôn tập dùng số này. |
| P0 | Nhận định tải học trái với số thẻ tồn | `loadVerdict` dựa vào `end_backlog` của kịch bản thường; thêm ba số “xong mỗi ngày / cần mỗi ngày / tồn cuối kỳ” (`loadNumbers`). |
| P1 | Ngày đang diễn ra bị tính là ngày bỏ học | `motivation::rhythm::regularity` và `growth` `span_days` kết thúc cửa sổ ở hôm qua khi hôm nay chưa học. |
| P1 | Nhận định Coach cũ lẫn với cái đang áp dụng | `topInsights` giữ bản mới nhất mỗi loại, ghi “từ dd/mm”; bản cũ ở “Xem tất cả”. |
| P1 | Kanji gợi ý tràn chữ, nghĩa tiếng Anh | Gợi ý có nghĩa tiếng Việt xếp trước; mục chỉ có nghĩa tiếng Anh được xếp hàng soạn nền (`prefetch::enqueue_shown`) và gắn nhãn EN; ô chữ cắt 2 dòng. |
| P1 | Giao diện không đổi khi AI soạn xong, phải tải lại | `web/src/ai-watch.js`: theo dõi `/api/ai/jobs` (4 giây khi có việc đang chạy, 30 giây khi rảnh, khi quay lại tab); việc xong thì phát sự kiện `lingora:ai-done`, các màn Hôm nay, Coach, Tiến bộ, Lộ trình, Kanji, Ngữ pháp tải lại phần liên quan và loé viền nhẹ (`data-ai-fresh`, tôn trọng reduced motion). Một thông báo ngắn tự tắt sau 5 giây, cách nhau ít nhất 20 giây, không hiện khi đang ôn. |
| P1 | Giao diện nhảy khi chuyển tab | `scrollbar-gutter: stable`; nhãn tab giữ chỗ cho chữ đậm. Phần thanh cuộn suy từ trình duyệt có thanh cuộn cố định, chưa đo được ở trình duyệt thử. |
| P1 | Bấm Back không về đúng chỗ | `web/src/back-nav.js`: nhớ vị trí cuộn và phần tử vừa bấm theo từng mục lịch sử; Back/Forward cuộn về chỗ cũ và chiếu sáng nhẹ phần tử đó. |
| P2 | Liên kết có gạch chân | Bỏ gạch chân toàn app; liên kết nhận biết bằng màu, chữ đậm và nền khi rê chuột. |
| P2 | Phím tắt 1 2 3 4 hiện trên điện thoại | Mọi nhãn phím tắt chỉ hiện khi có chuột và màn rộng từ 768px. |
| P2 | Vòng sáng quanh nút Lộ trình lệch | Vòng tính theo độ dày cạnh nổi (`--lift`) của nút. |
| Đợt B | Lộ trình quá nhiều thông tin một lúc | Ba tab: **Hành trình** (chặng hiện tại, một câu của Coach, Radar chỉ khi có phát hiện, con đường phía trước), **Chiến lược** (thẻ chiến lược, phương án nhịp học, “Phân tích chuyên sâu” gập lại), **Mô phỏng** (thử số phút). `ForecastPanel` nhận `parts` để mỗi tab chỉ hiện phần của mình; Tiến bộ dùng phần chỉ số. Chi tiết chặng hai mức: mặc định gọn, “Khám phá chặng học” mở thêm. |

## Daily Classroom vòng 2 · tinh chỉnh Lộ trình, C1 và C2 (`nhanxet.md` 12/12/2026, vòng sau)

| Mục nhận xét | Việc | Cách làm |
| --- | --- | --- |
| §2 Hành trình | Con số và nút dễ hiểu sai | Chặng hiện tại ghi “x% phạm vi chương đã tiếp cận” và “x/y mục đã học lần đầu”. Chỉ còn một nút chính “Vào bài học hôm nay”; nút trong chi tiết điểm hiện tại là nút phụ. Lời Coach chỉ lấy câu đầu (`firstSentence`). Icon của điểm Unit là chữ Hán đầu tiên trong mẫu. Có chú thích “Đã vững / Đã học hết, đang củng cố” (`doneTone`, điểm `learned` nhạt hơn). Tên mẫu ngữ pháp trong mẫu điểm dùng `display_pattern_of` (không còn ghi chú tiếng Anh). Đích đến tách “Ngày thi” với “Dự kiến học xong chương trình”. Chương bắt đầu sau ngày thi có ghi chú cảnh báo. |
| §3 Chiến lược | Quá nhiều chữ một lúc | Thẻ chiến lược gồm một câu khuyên (`strategyHeadline`), lời Coach, hai ngày (thi và dự kiến xong), khoảng cách và độ tin cậy. Sếp chọn một trong ba nhịp để xem chi tiết (ba số lớn sau một năm, số phút tháng 12, nút chọn). “So sánh chi tiết cả ba phương án” gập lại. |
| §4 Lời AI cũ | Lời Coach có số đã lệch với số hôm nay | `coach::pace::still_fits`: lời AI chỉ hiện khi cùng tín hiệu, cùng bộ số liệu và mọi số lệch không quá 10%. Nếu không thì hiện lời code soạn, còn lời AI vào “Lịch sử chiến lược” (`Advice.previous`). |
| §5 Mô phỏng | Hai bộ mô phỏng tách nhau | Một bộ chọn số phút. Kết quả gồm ba thanh “nhịp hiện tại + phần tăng thêm” (`kindBars`), ngày dự kiến xong, khối “Sức mạnh của thêm một từ” (`plusOneWords`) và nút đổi mục tiêu. Bảng tính nằm trong “Xem bảng tính chi tiết”. |
| §6 `coach_pace` kẹt | Lời AI có chữ số nên bị từ chối nhiều lần | Các số khớp đúng với số liệu được tự thay bằng `{khoá}` (`ground_numbers`), và chữ “phút phút” lặp được bỏ. Số lạ còn sót bị báo đích danh để AI sửa. Phân loại lỗi: mất kết nối thì chờ lâu dần (2 phút, nhân đôi mỗi lần, tối đa 1 giờ); lỗi khuôn thì thử sửa một lần sau 1 phút, sai lần hai thì dừng và dùng lời code. Huy hiệu lỗi chỉ đếm việc không có phương án dự phòng (`counts.attention`). |
| §7 Cập nhật khi AI xong | Thông báo kỹ thuật, tải lại cả màn | Thông báo có nghĩa, ví dụ “Lingora Coach đã chuẩn bị xong bài học · Bài ngữ pháp 〜に đã sẵn sàng.” (`JobBrief.subject`), tự tắt sau 6 giây và chỉ hiện ở tab đang mở. Các tab dùng chung kết quả qua `BroadcastChannel`. Coach chỉ loé khi dữ liệu thật sự đổi. Màn Ngữ pháp không tải lại khi sếp đang làm bài. Liên kết nằm trong đoạn văn có gạch chân mảnh để không chỉ nhận biết bằng màu. |
| C1 (P0) | Thời gian học chưa tính phần giới thiệu | Bảng `intro_view` (migration 0020) ghi thời gian xem phần giới thiệu, gửi qua `POST /api/items/{id}/intro`; bấm bỏ qua thì không ghi. `memory::intro_cost` lấy trung vị 40 lần gần nhất khi đã có từ 5 lần; chưa đủ thì dùng giả định 15 giây (từ), 60 giây (ngữ pháp), 25 giây (kanji). Ngân sách mục mới mỗi ngày (`QUOTA_FORMULA = 3`), bộ mô phỏng (ghi rõ giả định), số phút khối “Học mới” trên Hôm nay và thời gian học trong ngày (Tiến bộ) đều tính phần này. Với cùng số phút, số mục mới mỗi ngày giảm một chút; đây là chủ ý. |
| C2 (P0) | Bài giảng ngữ pháp chưa có sẵn khi tới lượt | `prefetch::enqueue_lessons`: chọn các mẫu ngữ pháp sắp học (Hôm nay và 3 mục kế tiếp của bộ xếp) chưa có bài giảng, và xếp việc soạn nền, mỗi lúc tối đa 3 việc đang mở. |

### Đợt C · phần còn lại (chưa làm)

- **Unit Teaching Plan**: đề xuất khuôn và cơ chế ở `docs/unit-teaching-plan.md`, chờ sếp chốt. C3–C5 làm sau khi chốt:
  - C3: kết nối từ, chữ Hán và ngữ pháp trong cùng buổi.
  - C4: luyện có hướng dẫn, không ghi FSRS.
  - C5: bài đọc tổng hợp theo Unit.
- C6: Radar dùng phương án nhiễu cùng loại từ, gần cấp độ, gần nhóm nghĩa, và dùng kết quả Daily Classroom đúng loại bằng chứng.
- C7: ở Tiến bộ, bấm “N kiến thức đã bắt đầu học” để xem danh sách. Màn Bài học hướng tới thư viện khám phá kiến thức; bộ bài thủ công để ở khu riêng.
- C8: animation nhẹ ở điểm chuyển giai đoạn của buổi học. Science Layer kiểm registry, tra nguồn cho Worked Examples, Scaffolding, Cognitive Load Management, Transfer of Learning trước khi thêm.
- Nghiệm thu bằng giáo trình ngày 12/12/2026, xem bằng mắt bài giảng và bài đọc thật.
- Số thời gian giới thiệu là giả định cho tới khi có đủ 5 lần xem mỗi loại; sau đó app tự dùng số đo thật.

## Thứ tự và phụ thuộc

1. Đợt 1 và 2 không cần gì thêm, làm ngay.
2. Đợt 3 cần dự báo lịch ôn; đợt 4 dùng lại mô phỏng và dự báo của đợt 3. Các đợt 5 và 6 của `phuongphaphocj.md` (phương pháp sư phạm có cấu trúc cho bài giảng; hiển thị toàn app và kiểm tổng thể) đi cùng đợt 5 và 6 ở đây.
3. Đợt 5a làm song song được với đợt 2; 5b cần chốt bộ khối.
4. Đợt 6 sau cùng.

Mỗi đợt xong theo «Kiểm tra và xong» của `AGENTS.md`: test phần luật và phép tính, chạy bằng `docker compose up`, thử trên khung điện thoại.

## Việc còn chờ sếp quyết

- Bộ khối bài giảng đợt đầu (9 khối ở 5b) đã đủ chưa.
- Dạng bài mới nào được thêm ở 5d.
- Danh sách nhóm chức năng ngữ pháp ở 5c.
- Giới hạn cho mức «điều chỉnh trong giới hạn» của nhịp học (ví dụ ±1 từ mỗi ngày không cần duyệt). Giai đoạn đầu: luôn chờ duyệt (sếp chốt 11/12/2026); xét lại khi đã có dữ liệu đánh giá đề xuất.
- Khuôn, nơi lưu và sự kiện kích hoạt của Unit Teaching Plan (`docs/unit-teaching-plan.md`, mục “Câu hỏi cần sếp chốt”).
