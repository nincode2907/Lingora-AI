# Kế hoạch: Language learn

Mỗi mốc là một ticket trong Lab cải tiến. Việc ghi «sếp dùng thử» do người tick, không phải AI.

## Mốc 1 · Khung app, kho kiến thức có liên kết và ôn từ vựng

Xong khi: Chạy một lệnh Docker là mở được web trên máy tính và trên điện thoại qua Tailscale, ôn được từ N5 thông dụng lấy từ dữ liệu JLPT bằng thẻ lật (nghĩa tạm bằng tiếng Anh). Mỗi từ là một đơn vị kiến thức có thẻ ôn riêng theo kỹ năng, lịch của từng thẻ thay đổi theo câu trả lời, mọi lượt trả lời đều được lưu lại, và bấm «bỏ từ này» thì từ đó không hiện lại. Từ thẻ từ vựng mở được màn hình kanji của từng chữ: âm On, Kun, số nét, cấu tạo chữ, các chữ chung thành phần, âm Hán Việt nếu dữ liệu có (nghĩa tạm bằng tiếng Anh). Từ một thành phần (ví dụ 木) mở được bản đồ các chữ chứa nó và bấm vào ô nào thì sang màn hình kanji của chữ đó. Có con số dữ liệu Unihan phủ được bao nhiêu phần trăm kanji trong kho.

- [x] Dựng máy chủ Rust, SQLite và Docker, tách sẵn 6 phần (hồ sơ người học, bộ xếp lộ trình, bộ nhớ, nội dung, đánh giá, động lực)
- [x] Nạp từ điển, danh sách từ JLPT và dữ liệu kanji (KANJIDIC2, thành phần từ KRADFILE hoặc KanjiVG, âm Hán Việt từ Unihan kèm đo độ phủ) thành đơn vị kiến thức; bảng liên kết chung có loại, tự nối từ với kanji và kanji với thành phần
- [x] Tách đơn vị kiến thức và thẻ ôn theo kỹ năng: mỗi thẻ có lịch FSRS riêng, ghi lại mọi lượt trả lời kèm thời gian trả lời, có nút «đã biết» và «bỏ từ này»
- [x] Màn hình ôn thẻ lật, màn hình kanji và bản đồ thành phần kanji (chỉ xem) ưu tiên điện thoại, cài được như app (PWA), kèm hướng dẫn mở qua Tailscale Serve
- [ ] Sếp ôn thử từ N5, mở thử màn hình kanji và bản đồ thành phần trên máy tính và điện thoại _(sếp dùng thử)_

## Mốc 2 · AI soạn bài, luyện từ vựng, thẻ ôn kanji và buổi học 5 phút

Xong khi: Sếp chọn một cấp độ hoặc chủ đề, app lấy từ trong dữ liệu JLPT, AI thêm nghĩa tiếng Việt và câu ví dụ thành bài học rồi lưu lại; mỗi câu ví dụ nối với các từ trong câu; sếp sửa được nghĩa ngay trên thẻ và AI soạn lại cũng không ghi đè bản đã sửa; đưa bài vào lịch ôn và ôn bằng cả ba dạng: thẻ lật, chọn nghĩa, gõ cách đọc bằng kana. Thẻ «nhìn nghĩa nhớ từ» chỉ xuất hiện khi hai thẻ kia của từ đó đã vững. Kanji của các từ trong bài có nghĩa tiếng Việt, âm Hán Việt đầy đủ (chỗ AI điền có đánh dấu) và mẹo nhớ ghi rõ là do AI nghĩ ra; từ có âm Hán Việt dễ hiểu sai nghĩa có cảnh báo; tất cả sửa tay được. Kanji của các từ đang học có thẻ ôn riêng với lịch FSRS, chữ mới được gợi ý theo nhóm chung thành phần mà không bắt học lại thành phần của chữ sếp đã biết, và bấm «Luyện tập chữ này» trên màn hình kanji thì chữ đó vào lịch ôn. Màn hình chính có nút «Bắt đầu 5 phút»: bấm một lần là vào học ngay một gói câu đã soạn sẵn, kể cả khi ngắt codex-server; gói mở đầu bằng câu dễ, hết gói hiện thành quả (số thẻ đã ôn, mục mới, số phút) cùng hai lựa chọn «học thêm 5 phút» và «xong hôm nay».

- [x] Kết nối codex-server; AI bổ sung nghĩa tiếng Việt và ví dụ theo khuôn cố định, kiểm tra rồi lưu để không sinh lại; nối câu ví dụ với các từ trong câu; không ghi đè nội dung đã sửa tay
- [x] Màn hình xem bài, thêm vào lịch ôn, sửa tay ngay trên thẻ; thêm dạng «chọn nghĩa», «gõ cách đọc bằng kana» và thẻ «nhìn nghĩa nhớ từ» mở sau khi hai thẻ kia đã vững
- [x] Kanji: AI soạn nghĩa tiếng Việt, âm Hán Việt còn thiếu, cảnh báo từ Hán Việt dễ hiểu sai và mẹo nhớ (lưu lại, sửa tay được); thẻ ôn kanji riêng có lịch FSRS, chỉ mở cho chữ trong từ đang học hoặc trong phạm vi mục tiêu, gợi ý chữ mới theo nhóm chung thành phần, không khoá tầng; nút «Luyện tập chữ này»
- [x] Buổi học 5 phút một chạm: gói câu ước chừng 5 phút lấy từ thẻ đến hạn gấp nhất và nội dung đã lưu, xếp dễ trước, khó giữa, nhẹ cuối; màn hình kết thúc có tổng kết buổi và hai lựa chọn «học thêm 5 phút», «xong hôm nay»
- [ ] Sếp kiểm tra chất lượng nghĩa tiếng Việt, ví dụ, âm Hán Việt và mẹo nhớ AI soạn, thử các dạng ôn từ, ôn kanji và buổi 5 phút trên điện thoại _(sếp dùng thử)_

## Mốc 3 · Ngữ pháp, bài tập động và học từ lỗi sai

Xong khi: Một bài ngữ pháp có giải thích tiếng Việt (sửa tay được), có danh sách mẫu cần biết trước và ít nhất 3 dạng bài khác nhau do AI sinh, hiển thị đúng trên điện thoại và chấm được ngay không chờ AI; câu điền chỗ trống nhận cả đáp án đúng khác đáp án mẫu, lượt bị chấm sai oan sửa lại được bằng nút «tính là đúng». Mỗi câu sai được ghi kèm nhóm lỗi và nguyên nhân; nhầm giữa hai mẫu thì hai mẫu được nối «dễ nhầm», có bài đối chiếu và một câu kiểm tra lại ở buổi sau.

- [ ] Nạp danh sách mẫu ngữ pháp theo cấp JLPT, kèm liên kết «cần biết trước» do AI đề xuất và sếp sửa được
- [ ] Bộ dạng bài cố định (chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu) và giao diện tự dựng theo từng dạng; câu có gợi ý tiếng Việt, lưu nhiều đáp án hợp lệ, có nút «tính là đúng»
- [ ] Mẫu ngữ pháp vào lịch ôn ngắt quãng, sửa tay được giải thích
- [ ] Học từ lỗi sai: AI phân tích nguyên nhân ở nền, ghi nhóm lỗi vào hồ sơ, nối hai mục dễ nhầm, sinh bài đối chiếu và hẹn câu kiểm tra lại; sai cùng nhóm lỗi 3 lần thì AI giảng lại theo cách khác
- [ ] Sếp làm thử các dạng bài, thử cả đáp án đúng khác đáp án mẫu và cố ý nhầm hai mẫu để xem bài đối chiếu _(sếp dùng thử)_

## Mốc 4 · Nhập tài liệu của sếp và đọc hiểu cơ bản

Xong khi: Sếp dán một đoạn tài liệu hoặc tải một file text/PDF có chữ, app liệt kê từ và mẫu ngữ pháp tìm được kèm cách đọc đã đối chiếu từ điển; sếp chọn xong thì các mục đó có nghĩa tiếng Việt, ví dụ, bài tập, nằm trong lịch ôn và xem được mục nào đến từ tài liệu nào. Mở được một bài đọc hiểu gồm một đoạn văn ngắn kèm 2–3 câu chọn đáp án; làm xong thì kết quả hiện trong hồ sơ người học ở kỹ năng đọc, còn đoạn văn không vào lịch ôn.

- [ ] Nhận tài liệu: dán chữ, file text, PDF có chữ; app tự tách chữ và cắt đoạn tài liệu dài
- [ ] AI rút từ và mẫu ngữ pháp, đối chiếu từ điển; màn hình duyệt để sếp chọn mục thêm vào kho, mục được nối với tài liệu nguồn, mục đã có không thêm trùng
- [ ] AI soạn nghĩa, ví dụ và bài tập cho mục đã chọn, dựa vào chính tài liệu
- [ ] Đọc hiểu cơ bản: AI soạn đoạn văn ngắn từ mục đã học hoặc trích từ tài liệu, kèm 2–3 câu chọn đáp án; kết quả ghi vào hồ sơ người học như một kỹ năng riêng
- [ ] Sếp nhập thử một tài liệu thật, làm thử một bài đọc và kiểm tra kết quả _(sếp dùng thử)_

## Mốc 5 · Khảo sát, bộ xếp lộ trình, động lực và dùng thật

Xong khi: Sếp làm khảo sát và bài dò nhanh khoảng 20 câu xong thì thấy màn hình lộ trình (mục tiêu, độ phủ từng cấp, lỗ hổng, ngày dự kiến đạt mục tiêu, các chặng 2–4 tuần và cột mốc gần nhất 3–7 ngày); mục trả lời đúng trong bài dò được ghi «biết từ trước», mục sai hiện thành lỗ hổng. Mục đã đánh dấu «đã biết» không hiện thành bài mới; trả lời sai một câu dò thì mục đó quay lại lịch học; bài mới không đòi mẫu cần biết trước mà sếp chưa thuộc; đổi mục tiêu hoặc thời gian học thì danh sách bài kế tiếp và ngày dự kiến đổi theo, thành tựu đã đạt không mất, và xem lại được lộ trình trước cùng lý do đổi. Bấm «học thêm» thì có thêm thẻ mới trong ngày và ngày dự kiến đạt mục tiêu được tính lại. Chọn mục tiêu thi JLPT mà bỏ hẳn một phần thi thì có cảnh báo. Màn hình hôm nay có nút «Bắt đầu 5 phút» ở trên cùng, chia khối việc kèm số phút ước tính và nói được vì sao chọn các bài đó. Sếp học 7 ngày liền trên cả máy tính và điện thoại: mỗi ngày có bài mới, bài ôn đúng hạn và thanh mục tiêu ngày đầy dần theo khối việc đã xong; học xong có tổng kết kèm số phút đã học và so với hôm qua; thẻ tiến bộ có ba tab Hôm nay, 7 ngày, 30 ngày với số mục «vững» tăng dần; lịch ô màu tô đúng ngày đạt mục tiêu, ngày giữ nhịp, ngày nghỉ và hiện độ đều đặn; ít nhất một thành tựu được ghi vào nhật ký hành trình kèm ngày; thống kê xem được thời gian học từng ngày và tổng thời gian tích luỹ. Chuỗi ngày học nghỉ 1 ngày trong tuần không bị về 0. Tiến bộ tuần so với tuần trước và bằng chứng tiến bộ hằng tuần chạy đúng trên dữ liệu thử hai tuần; sếp xem số thật từ tuần thứ hai.

- [ ] Khảo sát tự đánh giá (trình độ, loại mục tiêu, ngày thi, thời gian mỗi ngày, kỹ năng tạm bỏ), bài dò nhanh khoảng 20 câu chọn đáp án quanh mức tự đánh giá, đánh dấu hàng loạt mục đã biết, màn hình chờ lập lộ trình
- [ ] Bộ xếp lộ trình: tính điểm chọn bài kế tiếp theo mục tiêu, giá trị, mục cần biết trước và lỗ hổng, lưu lý do từng bài; chia số thẻ mới mỗi ngày (cả từ, ngữ pháp và kanji) theo mục tiêu và thời gian, có nút «học thêm»; xen câu dò; dựng chặng 2–4 tuần và cột mốc 3–7 ngày; tính lại khi đổi mục tiêu hoặc thời gian, lưu bản trước và lý do; AI rà mỗi tuần và đề xuất để sếp duyệt
- [ ] Màn hình lộ trình và màn hình hôm nay: độ phủ từng cấp, lỗ hổng, chặng và cột mốc gần nhất, nút «Bắt đầu 5 phút» ở trên cùng, các khối việc kèm số phút ước tính, mục «vì sao hôm nay học những bài này», cảnh báo bỏ phần thi bắt buộc, thanh mục tiêu ngày theo khối việc với ba mức giữ nhịp, đạt mục tiêu, học thêm
- [ ] Phần động lực: tính thời gian học từ thời gian trả lời; so với hôm qua và tiến bộ tuần; thẻ tiến bộ Hôm nay, 7 ngày, 30 ngày với bậc «vững»; lịch ô màu, độ đều đặn và chuỗi ngày học (nghỉ 1 ngày mỗi tuần); thành tựu theo năng lực và nhật ký hành trình; bằng chứng tiến bộ hằng tuần; kiểm các phần so sánh theo tuần bằng dữ liệu thử
- [ ] Sếp dùng thật 7 ngày (có ít nhất một ngày chỉ học 5 phút), thử đổi mục tiêu một lần và ghi lại chỗ vướng; sang tuần thứ hai xem tiến bộ tuần và bằng chứng tiến bộ bằng số thật _(sếp dùng thử)_

## Câu hỏi

- Ngày chỉ học một buổi 5 phút (mức «giữ nhịp») có giữ chuỗi ngày học không? **(còn mở)**
- Âm Hán Việt lấy từ đâu cho đủ và đúng? **(còn mở)**
- Nhóm chữ theo thành phần gợi âm (青 → セイ) lấy dữ liệu từ đâu? **(còn mở)**
