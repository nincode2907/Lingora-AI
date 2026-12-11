# Lingora AI

Web app chạy Docker, một người dùng (sếp), chạy local: học từ vựng, kanji và ngữ pháp tiếng Nhật bằng ôn ngắt quãng (FSRS); AI (qua codex-server) soạn bài, sinh bài tập và phân tích lỗi. Dùng trên máy tính và điện thoại (PWA qua Tailscale Serve).

Trạng thái: đang làm Mốc 1 trong `docs/plan.md`. Đã có khung máy chủ (`server/`), giao diện (`web/`), `Dockerfile` và script tải dữ liệu gốc (`scripts/fetch-sources.sh`).

## Công nghệ (đã chốt)

- Máy chủ: Rust (Axum) + SQLite, lịch ôn bằng thư viện FSRS của Rust.
- Giao diện: Svelte dạng PWA, ưu tiên điện thoại.
- AI: gọi codex-server, chỉ gửi và nhận chữ.
- Đóng gói: một container Docker phục vụ cả API lẫn giao diện đã build.

## Đọc gì khi nào

- Bố cục thư mục, 6 phần của máy chủ, quy ước dữ liệu và AI: `docs/architecture.md` — đọc trước khi thêm module, bảng hoặc lời gọi AI.
- Chức năng đã chốt và lý do: `docs/features.md`. Mốc và tiêu chí xong: `docs/plan.md`. Ý tưởng gốc: `docs/idea.md`.
- Kế hoạch nâng cấp Coach, Hôm nay, luồng học, Lộ trình và Ngữ pháp (rút từ `nhanxet.md`, `nguphapnhanxet.md`): `docs/coach-plan.md`. Văn mẫu của Coach: `docs/coach-mau.md` — đọc trước khi sửa lời nhắc hoặc lời do code soạn.
- `docs/ban-bac.md` là biên bản bàn bạc dài (~590 dòng); chỉ tìm theo từ khoá khi cần lý do của một quyết định, đừng đọc cả tệp.
- Chạy local, cổng, Tailscale: `README.md`.

## Ranh giới kiến trúc

- Máy chủ là một crate, tách 6 module: `profile` (hồ sơ người học), `planner` (bộ xếp lộ trình), `memory` (FSRS), `content` (nội dung), `assessment` (đánh giá), `motivation` (động lực). Module gọi nhau qua hàm công khai, không đọc thẳng bảng của module khác.
- Tách «đơn vị kiến thức» (từ, kanji, mẫu ngữ pháp) và «thẻ ôn» (một kỹ năng của mục đó); mỗi thẻ có lịch FSRS riêng. Mọi lượt trả lời đều được ghi lại kèm thời gian trả lời.
- Liên kết giữa các mục nằm trong một bảng liên kết chung có cột loại, trong SQLite. Không dùng cơ sở dữ liệu đồ thị hay vector.
- Dữ liệu không gắn cứng vào tiếng Nhật: mục nào cũng có mã ngôn ngữ.
- FSRS chỉ trả lời «khi nào ôn lại»; «học gì tiếp» là việc của `planner`, bằng luật tính điểm, có lưu lý do.

## Luật về AI (bất biến)

- Không gọi AI theo từng lần bấm nút. Chấm bài, lịch ôn, thống kê, chọn bài kế tiếp do app tự tính; AI chạy ở nền. Ngoại lệ duy nhất: sếp gửi một câu hỏi cho Coach (xem «Chat với Coach»).
- Lingora Coach (đổi ngày 10/12/2026, mở rộng ngày 11/12/2026, sếp duyệt): AI được chạy nền theo sự kiện có ý nghĩa (xong buổi học, sang ngày mới ở lần mở app đầu tiên của ngày, tổng kết tuần, đạt cột mốc, đổi mục tiêu, phát hiện lỗi lặp lại) để nhận định, ghi trí nhớ người học và đề xuất chiến lược (tỉ lệ kỹ năng, phương pháp, nhóm bài, nhịp học). Mỗi sự kiện tối đa một việc AI; không có thay đổi đáng kể thì dùng kết quả đã lưu. Coach xưng «em», gọi người học là «sếp».
- Cổng dữ liệu: Coach chỉ nói khi code đã tính ra căn cứ đủ lớn; mỗi nhận định lưu kèm con số làm căn cứ, thời điểm tạo và thời điểm hết hiệu lực. Không khen ngẫu nhiên, không gán điểm yếu chưa được kiểm tra, không nhận xét tiêu cực về giai đoạn trước khi sếp bắt đầu dùng app.
- Quyền của Coach chia ba mức: tự làm (đổi ví dụ, cách giải thích, chọn dạng bài, chọn khối bài giảng, đặt tên và nhóm Unit trong phạm vi mục code đã chọn); điều chỉnh trong giới hạn sếp cho phép, có ghi lịch sử; chờ sếp duyệt (đổi chiến lược lớn, mục tiêu, số phút, nhịp học mới mỗi ngày, thứ tự và phạm vi lộ trình). Coach không sửa dữ liệu học, không tính lịch ôn.
- Coach nhớ các đề xuất trước của mình và đánh giá lại chúng sau thời gian áp dụng.
- Chat với Coach (mở ngày 11/12/2026, sếp duyệt): mỗi câu sếp gửi được gọi AI. Coach chỉ trả lời bằng số liệu lấy qua bộ công cụ cố định do code cung cấp (hồ sơ, lỗ hổng, dự báo lịch ôn, mô phỏng nhịp học…); công cụ chỉ đọc, trừ «ghi nhận định» và «tạo đề xuất chờ duyệt». Câu trả lời lưu kèm căn cứ. Ngắt codex-server thì các câu hỏi dựng sẵn vẫn được code trả lời bằng số thật.
- Văn mẫu của Coach nằm ở `docs/coach-mau.md`: lời nhắc AI học giọng và cách lập luận từ đó, không chép con số trong mẫu.
- Kết quả AI phải đúng khuôn cố định, được kiểm tra rồi mới lưu, và lưu để dùng lại (không sinh lại).
- AI không được ghi đè nội dung sếp đã sửa tay, cũng không ghi đè dữ liệu học.
- Từ, cách đọc, cấp độ, dữ liệu kanji lấy từ dữ liệu gốc (JMdict, danh sách JLPT, KANJIDIC2, KRADFILE/KanjiVG, Unihan). AI không tự bịa từ; chỗ AI điền phải đánh dấu.
- Ngắt codex-server thì vẫn ôn và học được nội dung đã lưu.
- Bài tập chỉ thuộc bộ dạng cố định (chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu); bài giảng chỉ gồm các khối thuộc bộ khối cố định (công thức, ví dụ phân tích, so sánh, sơ đồ hướng, dòng thời gian…). AI chọn dạng, chọn khối và trả dữ liệu theo khuôn; giao diện tự dựng. Thêm dạng bài hay khối mới phải thêm khuôn và phần kiểm ở máy chủ. AI không vẽ giao diện tuỳ ý, không sinh mã chạy được.

## Thương hiệu

Tên và logo đã chốt (ticket #35). Giao diện lấy chữ từ `assets/brand/brand.json`, không gõ lại ở nhiều nơi.

| Dùng cho | Tên |
| --- | --- |
| Tên hiển thị | Lingora AI |
| Tên đầy đủ | Lingora — AI Language Learning |
| Slogan | Small steps. Smarter learning. |
| Trợ lý AI | Lingora Coach |
| Lộ trình | Lingora Path |
| Chế độ 5 phút | Lingora Quick |
| Tiến bộ | Lingora Growth |

- Các tên trên là tên riêng, giữ nguyên tiếng Anh; chữ giao diện khác vẫn bằng tiếng Việt.
- Logo trong `assets/brand/`: `lingora-icon.png` (icon gốc 1254×1254), `lingora-brand-sheet.png` (icon kèm chữ «Lingora AI» và slogan). Cỡ dùng sẵn trong `assets/brand/icons/`: `favicon.ico` (16/32/48), `favicon-32.png`, `apple-touch-icon.png` (180), `icon-192.png`, `icon-512.png`.
- Thư mục repo là `Lingora-AI`. Mã định danh kỹ thuật giữ là `language-learn`: id project trong My Lab và Dev Hub, `name:` trong `compose.yaml` (đổi sẽ tạo project Docker mới), tên miền `language-learn.localhost`.
- Không tự vẽ hay sửa logo; cần cỡ mới thì cắt từ `lingora-icon.png`.

## Giao diện

- Toàn bộ chữ hiển thị bằng tiếng Việt, `lang="vi"`, có favicon. Giữ nguyên thuật ngữ, tiếng Nhật và mã định danh.
- Thiết kế cho màn hình điện thoại trước.
- Không có điểm kinh nghiệm, lên cấp, linh vật, bảng xếp hạng, phần thưởng ảo hay thông báo dồn dập.

## Cổng và môi trường

- Khối cổng Dev Hub: 16200–16299. Web: 16200 (`APP_PORT`). Không dùng cổng ngoài khối, không sửa registry của Dev Hub.
- Cổng chỉ mở trên loopback (`127.0.0.1`). Điện thoại vào qua Tailscale Serve; không mở ra internet.
- Dữ liệu chạy (SQLite, bộ dữ liệu gốc tải về) nằm trong `data/`, không đưa vào git. Không đưa khoá bí mật vào repo; biến môi trường khai trong `.env.example`.

## Không được làm

- Không sửa `docs/ban-bac.md`, `docs/features.md`, `docs/idea.md`, `docs/plan.md`: các tệp này do Phòng ý tưởng quản lý.
- Không tự tick việc ghi «sếp dùng thử» trong `docs/plan.md`; người tick.
- Không tự chốt mục «Câu hỏi» còn mở trong `docs/plan.md`. Với chuỗi ngày học, luật cũ (ôn xong hết thẻ đến hạn) giữ nguyên cho tới khi sếp xác nhận.
- Không làm tài khoản, nghe nói, hay chức năng thuộc «Đợt sau» và «Không làm» trong `docs/features.md` khi chưa có ticket.
- Không xoá hay ghi đè `data/` (lịch sử học của sếp) nếu chưa được yêu cầu; đổi cấu trúc bảng bằng migration mới, không sửa migration đã chạy.

## Kiểm tra và «xong»

- Máy chủ (trong `server/`): `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`. Test dùng SQLite trong bộ nhớ và dữ liệu mẫu ở `server/tests/fixtures/`, không cần mạng.
- Giao diện (trong `web/`): `npm ci && npm test && npm run build` (`npm test` chạy `node --test`, không cần gói thêm). Chạy dev: `npm run dev` (cổng 16201, gọi API ở 16200).
- Xem giao diện của cây mã hiện tại: `sh scripts/preview.sh` dựng bản xem thử (máy chủ trong container Rust, giao diện `vite dev`, dữ liệu là bản sao của `data/lingora.db`, cổng mặc định 16280/16281). My Lab chụp các màn trong `scripts/screens.json` ở khung điện thoại và máy tính; thêm màn mới vào đó.
- Cả app: `docker compose up --build`. Chạy máy chủ ngoài Docker: `sh scripts/fetch-sources.sh data/sources` một lần, rồi `cd server && DATA_DIR=../data cargo run`.
- Một việc xong khi: đạt tiêu chí «Xong khi» của mốc, có test cho phần luật và phép tính (lịch ôn, chấm bài, tính điểm lộ trình, chuỗi ngày), chạy được bằng `docker compose up`, và đã thử trên khung nhìn điện thoại.

## Git workflow

- Làm trên nhánh hiện tại; chỉ commit hoặc push khi chủ sở hữu yêu cầu.
