# Kiến trúc và quy ước

Tài liệu tham chiếu cho người và AI viết mã. Nguồn quyết định: `idea.md`, `features.md`, `plan.md`. Tệp này chỉ ghi quy ước triển khai; nếu lệch với ba tệp kia thì ba tệp kia đúng.

Phần ghi **(đề xuất)** chưa được kiểm bằng mã chạy thật; ticket dựng khung ở mốc 1 xác nhận hoặc sửa rồi cập nhật tệp này.

## Bố cục thư mục (đề xuất)

```text
server/                 crate Rust (Axum)
  src/
    profile/            hồ sơ người học: trạng thái mục, nhóm lỗi, độ vững
    planner/            bộ xếp lộ trình: tính điểm, chặng, cột mốc, lý do
    memory/             FSRS: lịch từng thẻ ôn, nhật ký lượt trả lời
    content/            dữ liệu gốc, đơn vị kiến thức, liên kết, bài học, bài tập
    assessment/         chấm bài, bài dò, phân tích lỗi
    motivation/         tiến bộ, thành tựu, nhịp học, thời gian học
    ai/                 client codex-server, khuôn dữ liệu, hàng đợi việc nền
    http/               route Axum, phục vụ giao diện đã build
    db/                 kết nối SQLite
  migrations/           migration SQL đánh số, chỉ thêm mới
web/                    giao diện Svelte (PWA)
data/                   SQLite và bộ dữ liệu gốc tải về (không vào git)
Dockerfile              build web, build server, ảnh chạy
compose.yaml
```

## Sáu phần của máy chủ

| Module | Lo việc gì | Có gọi AI không |
| --- | --- | --- |
| `profile` | Trạng thái từng mục (chưa học, đang học, đã thuộc, biết từ trước, bỏ), nhóm lỗi, độ vững theo cấp, chủ đề, kỹ năng | Không |
| `planner` | Chọn bài kế tiếp bằng luật tính điểm, chia số thẻ mới mỗi ngày, chặng và cột mốc, lưu lý do | Chỉ lần rà hằng tuần, sếp duyệt mới áp dụng |
| `memory` | Lịch FSRS của từng thẻ ôn, ghi mọi lượt trả lời | Không |
| `content` | Nạp dữ liệu gốc, đơn vị kiến thức, bảng liên kết, bài học và bài tập đã lưu | Có, ở nền, để soạn nội dung |
| `assessment` | Chấm theo danh sách đáp án, bài dò, phân tích nguyên nhân sai | Chấm: không. Phân tích lỗi: có, ở nền |
| `motivation` | Tiến bộ, thành tựu, lịch ô màu, chuỗi ngày, thời gian học | Không (trừ bằng chứng tiến bộ hằng tuần) |

Chỉ module `ai` nói chuyện với codex-server. Các module khác gọi `ai` qua hàm có kiểu rõ ràng, không tự tạo lời gọi HTTP.

## Quy ước dữ liệu

- **Đơn vị kiến thức**: một từ, một kanji, một thành phần, một mẫu ngữ pháp. Có mã ngôn ngữ, nguồn gốc và trạng thái.
- **Thẻ ôn**: một kỹ năng của một đơn vị kiến thức, có lịch FSRS riêng. Từ vựng: hiểu nghĩa, đọc được, nhìn nghĩa nhớ từ (mở sau khi hai thẻ kia vững). Mẫu ngữ pháp: dùng trong câu. Kanji: nhìn chữ nhớ nghĩa và âm Hán Việt.
- **Lượt trả lời**: chỉ thêm, không sửa, không xoá. Ghi thẻ, kết quả, thời gian trả lời, dạng bài. Nút «tính là đúng» ghi một bản sửa, không xoá lượt gốc.
- **Liên kết**: một bảng chung `(từ mục, tới mục, loại)`. Loại: cần biết trước, câu ví dụ, tài liệu nguồn, chủ đề, kanji cấu thành, thành phần, dễ nhầm, đồng nghĩa, trái nghĩa.
- **Nguồn của từng trường**: nội dung hiển thị ghi rõ đến từ dữ liệu gốc, AI hay sếp sửa tay. Bản sửa tay luôn thắng; AI soạn lại không được ghi đè.
- **Ngưỡng**: «vững» khi lịch ôn giãn khoảng 1 tuần, «đã thuộc» khi các thẻ chính giãn khoảng 3 tuần.
- **Thời gian học**: tính từ lúc hiện câu tới lúc trả lời, mỗi câu tối đa khoảng 60 giây.
- **Ngày và tuần**: tuần tính từ thứ Hai đến Chủ nhật, theo giờ địa phương của sếp. Lưu thời điểm bằng UTC, đổi sang giờ địa phương khi tính ngày.

## Quy ước AI

- Mỗi loại việc AI có một khuôn dữ liệu cố định (nghĩa tiếng Việt, câu ví dụ, bài tập theo dạng, phân tích lỗi...). Kết quả sai khuôn thì bỏ và ghi lỗi, không lưu.
- Từ và cách đọc trong kết quả AI phải đối chiếu được với từ điển; mục không khớp thì đánh dấu để sếp duyệt.
- Việc AI chạy ở nền, có trạng thái (chờ, đang chạy, xong, lỗi) và thử lại được. Giao diện không chờ AI để chấm bài hay mở buổi học.
- Lưu kèm kết quả: loại việc, phiên bản khuôn, thời điểm. Không gọi lại cho cùng đầu vào đã có kết quả.
- Tài liệu dài do app tách chữ và cắt đoạn trước khi gửi.
- Địa chỉ codex-server lấy từ biến môi trường `CODEX_SERVER_URL`. Giao thức của codex-server chưa được ghi lại ở đây; ticket mốc 2 đọc từ project codex-server rồi bổ sung.

## Quy ước giao diện

- Tiếng Việt toàn bộ, `lang="vi"`, có favicon và manifest PWA.
- Thương hiệu lấy từ `assets/brand/`: `<title>` và `name` của manifest là «Lingora AI», `short_name` «Lingora»; favicon `icons/favicon.ico`, icon PWA `icons/icon-192.png` và `icons/icon-512.png`, `apple-touch-icon.png` cho iOS; `theme_color` theo `brand.json`. Tên, slogan và tên tính năng đọc từ `brand.json`.
- Mỗi dạng bài (chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu, thẻ lật, gõ kana) là một component nhận dữ liệu theo khuôn; thêm dạng mới phải thêm cả khuôn bên máy chủ.
- Thiết kế cho điện thoại trước, máy tính sau.

## Dữ liệu gốc và giấy phép

Phải kiểm tra điều khoản và ghi công nguồn trong app khi nạp ở mốc 1.

| Nguồn | Dùng cho | Ghi chú |
| --- | --- | --- |
| JMdict | Từ, cách đọc, nghĩa tiếng Anh, đánh dấu thông dụng | Giấy phép của EDRDG, cần ghi công |
| Danh sách JLPT của cộng đồng | Cấp độ từ và mẫu ngữ pháp | Không chính thức, cấp có thể lệch |
| KANJIDIC2 | Âm On, Kun, nghĩa, số nét | Giấy phép của EDRDG, cần ghi công |
| KRADFILE hoặc KanjiVG | Thành phần cấu tạo kanji | Chọn một nguồn ở mốc 1 |
| Unihan | Âm Hán Việt | Phải đo độ phủ (tiêu chí mốc 1) |

## Cổng

| Cổng | Dịch vụ | Trạng thái |
| --- | --- | --- |
| 16200 | Web (API và giao diện đã build), `APP_PORT` | Dev Hub đã cấp |
| 16201 | Máy chủ dev của giao diện (Vite), nếu cần khi phát triển | Đề xuất, trong khối, chưa ghi vào registry |
| 16202–16299 | Chưa dùng | |

## Việc để mốc 1 quyết

- Thư viện FSRS: bản chỉ xếp lịch hay bản có cả tối ưu tham số (nặng hơn khi build).
- Thư viện SQLite (`sqlx` hay `rusqlite`) và công cụ migration.
- SvelteKit dạng tĩnh hay Svelte với Vite thuần.
- KRADFILE hay KanjiVG cho thành phần kanji.
