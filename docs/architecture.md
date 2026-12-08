# Kiến trúc và quy ước

Tài liệu tham chiếu cho người và AI viết mã. Nguồn quyết định: `idea.md`, `features.md`, `plan.md`. Tệp này chỉ ghi quy ước triển khai; nếu lệch với ba tệp kia thì ba tệp kia đúng.

Bố cục thư mục và các lựa chọn ở «Việc mốc 1 đã quyết» đã có mã theo (ticket #30). Phần còn ghi **(đề xuất)** thì chưa có mã.

## Bố cục thư mục

```text
server/                 crate Rust (Axum); thư viện `lingora` + chương trình `lingora-server`
  src/
    profile/            hồ sơ người học: trạng thái mục, nhóm lỗi, độ vững
    planner/            bộ xếp lộ trình: tính điểm, chặng, cột mốc, lý do
    memory/             FSRS: lịch từng thẻ ôn, nhật ký lượt trả lời
    content/            dữ liệu gốc, đơn vị kiến thức, liên kết, bài học, bài tập
    assessment/         chấm bài, bài dò, phân tích lỗi
    motivation/         tiến bộ, thành tựu, nhịp học, thời gian học
    ai/                 client codex-server, khuôn dữ liệu, hàng đợi việc nền (đề xuất, mốc 2)
    http/               route Axum, phục vụ giao diện đã build
    db/                 kết nối SQLite, bộ chạy migration
  migrations/           migration SQL đánh số, chỉ thêm mới (nhúng vào mã lúc build)
  tests/                test tích hợp, dữ liệu mẫu trong tests/fixtures/
web/                    giao diện Svelte (PWA), Vite thuần, router dạng hash
scripts/fetch-sources.sh  tải dữ liệu gốc (chạy ở tầng build của Docker)
data/                   SQLite và bộ dữ liệu gốc tải về (không vào git)
Dockerfile              tải dữ liệu gốc, build web, build server, ảnh chạy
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
| 16201 | Máy chủ dev của giao diện (Vite, `npm run dev`) | Dùng khi phát triển, trong khối, chưa ghi vào registry |
| 16202–16299 | Chưa dùng | |

## Việc mốc 1 đã quyết

- **FSRS:** crate `rs-fsrs` (chỉ xếp lịch, không tối ưu tham số). Mọi chỗ dùng kiểu của crate nằm trong `server/src/memory/scheduler.rs`.
- **SQLite:** `rusqlite` (bản `bundled`) với bộ chạy migration tự viết: tệp `server/migrations/NNNN_*.sql` được nhúng vào mã, bảng `schema_migration` ghi bản đã chạy. Một kết nối dùng chung (`Mutex<Connection>`), truy cập trong `spawn_blocking`.
- **Giao diện:** Svelte với Vite thuần, router dạng hash tự viết, không dùng SvelteKit. Tên, slogan, màu và icon lấy từ `assets/brand/` lúc build (manifest PWA được sinh từ `brand.json`).
- **Thành phần kanji:** KRADFILE (bản JSON của jmdict-simplified); chữ thay thế của KRADFILE (ví dụ `化` đứng cho `亻`) được đổi sang dạng hiển thị. KanjiVG để dành cho thứ tự nét.

## Dữ liệu Mốc 1 (đã có mã)

- Đơn vị kiến thức: `knowledge_item` (`lang`, `kind` = `word` | `kanji` | `component`, `key`, cấp JLPT, cờ thông dụng, hạng, `retired_at`). Khoá của từ là `chữ viết|cách đọc`.
- Từ không còn trong danh sách đã đối chiếu (ví dụ do bộ nạp cũ nạp sai) không bị xoá: lần nạp đặt `retired_at` (migration `0002`). Từ đó không còn là bài mới, không vào hàng đợi ôn, máy chủ từ chối lượt trả lời mới (409, mã `item_retired`); thẻ, nhật ký và trạng thái vẫn giữ. Nạp lại mà từ xuất hiện lại thì bỏ dấu.
- Trường kèm nguồn: `item_field` (`origin` = `source` | `ai` | `manual`). Nạp lại chỉ cập nhật dòng `source`.
- Liên kết: `link(from_id, to_id, kind)`; Mốc 1 dùng `kanji_in_word` (từ → kanji) và `component` (kanji → thành phần).
- Thẻ ôn: `review_card` (khoá `(item_id, skill)`); Mốc 1 có `meaning` và `reading` cho mọi từ (từ chỉ có kana thì thẻ `reading` là đọc to từ kana). Khởi động thì bổ sung thẻ còn thiếu cho từ đang học (kho cũ có từ kana chỉ có thẻ `meaning`); không đổi lịch thẻ đã có, không đụng từ «đã biết» hay «bỏ». Nhật ký: `review_log`, trigger chặn UPDATE và DELETE.
- Trạng thái mục: `item_state` (`learning`, `mastered`, `known_before`, `dropped`); mục chưa có dòng là «chưa học».
- Chọn từ mới: `plan_pick` lưu lý do và ngày (giờ địa phương); tối đa 10 từ N5 thông dụng mỗi ngày.
- Thứ tự từ mới (trong từng cấp JLPT, ghi vào `sort_rank` lúc nạp), **đã chốt** (ticket #30, ý 16#2, thay cho «tần suất từ của JMdict» trong kế hoạch): từ có chữ Hán xếp theo hạng tần suất KANJIDIC2 của chữ Hán ít gặp nhất trong từ (lưu ở trường `kanji_rank`; chữ không có hạng tính là 3000), cùng hạng thì theo thứ tự danh sách JLPT; từ chỉ có kana giữ thứ tự danh sách JLPT và được chèn xen đều theo tỉ lệ, không dồn lên đầu. Lý do không dùng tần suất từ: bản đã ghim `3.6.2+20261201004531` của jmdict-simplified chỉ có cờ `common`, không có nhãn tần suất (`nfXX`); nhãn này chỉ có trong JMdict XML của EDRDG, mà tệp đó đổi hằng ngày, không ghim được phiên bản (build Docker sẽ không lặp lại được). Hạng KANJIDIC2 cũng đếm từ báo chí như `nfXX`, đã ghim theo bản jmdict-simplified và có test. Muốn đổi sang tần suất từ thật thì cần một nguồn tần suất từ ghim được phiên bản; đó là quyết định của sếp ở mốc sau, đổi xong thì tăng `IMPORTER_REVISION`.
- Đối chiếu JLPT–JMdict: dòng có `jmdict_seq` chỉ tính «khớp» khi mục đó có đúng cặp chữ viết – cách đọc của dòng; lệch cặp thì báo riêng và không nạp. Dòng không có số mục (hoặc số mục không còn trong JMdict) thì khớp theo cặp.
- KANJIDIC2 dùng bản `kanjidic2-all` (đủ chữ); nghĩa chỉ lấy tiếng Anh, chữ không có nghĩa tiếng Anh vẫn vào kho.
- Nạp dữ liệu là một giao dịch «tất cả hoặc không»; báo cáo lần thành công lưu ở `content_meta.import_report`, lần thất bại ở `content_meta.import_last_failure`. Lần nạp chỉ được ghi nhận khi đủ năm danh sách JLPT (`n5.csv` … `n1.csv`), tệp nào cũng có dòng từ và có dòng khớp JMdict.
- Dấu của lần nạp (`content_meta.sources_version`) gồm số bản bộ nạp (`IMPORTER_REVISION` trong `server/src/content/import.rs`) và nội dung `VERSIONS.txt`; số bản bộ nạp còn được lưu riêng ở `content_meta.importer_revision`. Máy chủ so số bản này độc lập với `VERSIONS.txt`, nên kho tạo bằng bộ nạp cũ được nạp lại một lần dù dữ liệu gốc không đổi hay thư mục nguồn không có `VERSIONS.txt`. Đổi cách nạp thì tăng số bản.
- Dấu vân tay bộ nguồn: `scripts/fetch-sources.sh` tải vào một thư mục tạm, kiểm từng tệp (không rỗng, JSON đủ dấu đóng, danh sách JLPT có dòng từ, Unihan có `kVietnamese`), ghi SHA-256 của mọi tệp vào `VERSIONS.txt`, rồi mới thay thư mục đích; bị ngắt giữa chừng thì bộ nguồn cũ còn nguyên. Trước khi nạp, máy chủ tính lại SHA-256: có `VERSIONS.txt` thì mọi tệp bắt buộc phải có dấu, mọi tệp trong thư mục phải có dấu, mọi dấu phải khớp; sai một chỗ là huỷ lần nạp (kho giữ nguyên, không đánh dấu từ nào). Không có `VERSIONS.txt` (bộ nguồn tự đặt tay) thì không có gì để đối chiếu và báo cáo nạp ghi `fingerprints_checked = 0`.
