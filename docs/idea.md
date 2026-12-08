# Ý tưởng: Language learn

Loại project: Web chạy Docker. Chốt ở Phòng ý tưởng của My Lab.

## Lời sếp lúc đầu

Sếp muốn hệ thống app học tiếng (bắt đầu bằng tiếng Nhật) luyện từ vựng và ngữ pháp, tạm thời chưa cần nghe nói theo các phương pháp và bài tập ôn tập hiện đại như ngắt quãng,... phải có AI, như các app local khác gọi tới codex-server. AI chuẩn bị được bài học và từ vựng ... sắp sếp được lộ trình tối ưu thiết kế giao diện phù hợp bài tập giao diện động,... Tham khảo technical và chức năng của các app top và hay trên thị trường rồi đề xuất cho sếp. À sếp tính viết bằng Rust được ko, còn UI thì tuỳ..

## Một Câu

Web app chạy Docker để học từ vựng và ngữ pháp tiếng Nhật, AI soạn bài, xếp lộ trình và sinh bài tập ôn ngắt quãng.

## Cho Ai

Chỉ mình sếp, chạy local, không cần tài khoản. Dùng trên máy tính và điện thoại, nối qua Tailscale.

## Quan Trọng Nhất

Mỗi ngày mở app là có sẵn bài mới và bài ôn đúng lúc sắp quên, do AI soạn theo trình độ của sếp.

## Xong Là Khi

Sếp học thật 7 ngày liền trên cả máy tính và điện thoại: mỗi ngày có bài mới và bài ôn đúng hạn, không phải tự soạn nội dung.

## Không Làm

Chưa làm nghe và nói, chưa làm tài khoản. Đợt đầu chỉ tiếng Nhật, không viết app điện thoại riêng (dùng PWA), không mở ra internet công khai, chưa nhập tài liệu từ ảnh chụp, sách scan hay link web, chưa sinh hình minh hoạ kanji.

## Công Nghệ

Máy chủ Rust (Axum) + SQLite, lịch ôn bằng thư viện FSRS của Rust, AI gọi qua codex-server, giao diện web Svelte dạng PWA, đóng gói Docker, truy cập từ điện thoại qua Tailscale Serve (HTTPS). Dữ liệu gốc: từ điển mở JMdict (Nhật–Anh), danh sách JLPT của cộng đồng, dữ liệu kanji KANJIDIC2 và KRADFILE hoặc KanjiVG, âm Hán Việt từ Unihan khi có, cộng tài liệu sếp tự đưa vào; nghĩa tiếng Việt do AI dịch rồi lưu lại. App tự tách chữ từ PDF và cắt tài liệu dài thành đoạn trước khi gửi AI, nên codex-server chỉ cần nhận chữ. Máy chủ tách 6 phần: hồ sơ người học, bộ xếp lộ trình, bộ nhớ (FSRS), nội dung, đánh giá, động lực.
