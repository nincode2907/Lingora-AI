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
    ai/                 client codex-server, khuôn dữ liệu, hàng đợi việc nền (mốc 2)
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

## Các phần của máy chủ

| Module | Lo việc gì | Có gọi AI không |
| --- | --- | --- |
| `profile` | Trạng thái từng mục (chưa học, đang học, đã thuộc, biết từ trước, bỏ), nhóm lỗi, độ vững theo cấp, chủ đề, kỹ năng | Không |
| `planner` | Chọn bài kế tiếp bằng luật tính điểm, chia số thẻ mới mỗi ngày, chặng và cột mốc, lưu lý do | Chỉ lần rà hằng tuần, sếp duyệt mới áp dụng |
| `memory` | Lịch FSRS của từng thẻ ôn, ghi mọi lượt trả lời | Không |
| `content` | Nạp dữ liệu gốc, đơn vị kiến thức, bảng liên kết, bài học và bài tập đã lưu | Có, ở nền, để soạn nội dung |
| `assessment` | Chấm theo danh sách đáp án, bài dò, phân tích nguyên nhân sai | Chấm: không. Phân tích lỗi: có, ở nền |
| `motivation` | Tiến bộ, thành tựu, lịch ô màu, chuỗi ngày, thời gian học | Không (trừ bằng chứng tiến bộ hằng tuần) |
| `coach` | Lingora Coach: bằng chứng, nhận định, trí nhớ người học, tổng kết tuần, đề xuất chiến lược | Có, ở nền, sau sự kiện; GET và nút bấm không gọi |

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
- Địa chỉ codex-server lấy từ biến môi trường `CODEX_SERVER_URL`. Giao thức: xem «Giao thức codex-server» bên dưới.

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
- Máy chủ nạp lại khi nội dung `VERSIONS.txt` đổi (lưu ở `content_meta.sources_version`) hoặc khi số bản bộ nạp (`IMPORTER_REVISION` trong `server/src/content/import.rs`, lưu ở `content_meta.importer_revision`) đổi. Đổi cách nạp thì tăng số bản.
- `scripts/fetch-sources.sh` tải vào một thư mục tạm, kiểm từng tệp (không rỗng, JSON đủ dấu đóng, danh sách JLPT có dòng từ, Unihan có `kVietnamese`), rồi mới thay thư mục đích; bị ngắt giữa chừng thì bộ nguồn cũ còn nguyên.

## Việc mốc 2 đã quyết (ticket #31)

### Giao thức codex-server (đã đối chiếu 10/12/2026)

Phần gọi nằm gọn trong `server/src/ai/client.rs`; đổi giao thức chỉ sửa tệp đó.

- App gửi `POST <CODEX_SERVER_URL>`, trên máy này là `http://host.docker.internal:15600/chat`, thân JSON `{"prompt": "...", "model": "...", "reasoning": "..."}` (từ mục #40; trước đó chỉ `prompt`), chờ tối đa 180 giây. `/chat` của codex-server kiểm thân chặt (trường lạ → 400), nên loại việc và phiên bản khuôn chỉ dùng trong app, không gửi đi.
- `model` và `reasoning` lấy từ cài đặt trong app (bảng `ai_setting`, màn Lingora Coach `#/ai`), mặc định `gpt-6-luna` / `low`. Nguồn (đọc ngày 10/12/2026, chỉ đọc): codex-server `src/schema.ts` khai `reasoning ∈ {minimal, low, medium, high, xhigh, max, ultra, persistent}`, `model` là chuỗi tuỳ ý 1–128 ký tự; `data/models.json` (`checked_on` 2026-10-02) liệt kê effort từng model. App chỉ cho chọn `gpt-6-luna`, `gpt-6.2-sol`, `gpt-6-sol`, `gpt-6-astra`, `gpt-6.1-terra` (`gpt-6.2-sol` thêm ngày 11/12/2026; lúc đó codex-server trả 502 «Codex turn failed» cho model này, các model kia chạy được) và `low`, `medium`, `high`, `xhigh` (`server/src/ai/settings.rs`). Đã `curl` thật: `gpt-6-luna` với `low`, `medium`, `high` trả 200 `{"ok":true,"output":"{\"ok\":1}"}`; `reasoning: "foo"` trả 400.
- `GET /health` (cùng máy, cổng và header `Host`) trả `{"ok":true,"provider":"codex","active_requests":0,"queued_requests":0}`; màn Lingora Coach dùng nó để báo kết nối (`GET /api/ai/health`), không phải lời gọi AI.
- codex-server trả `{"ok": true, "output": "..."}`. App lấy trường chuỗi `output` (hoặc `text`, `result`, `content`, `response`); không có thì lấy nguyên thân. Chữ lấy được phải là đúng một đối tượng JSON (được phép bọc trong khối ```json), rồi qua phần kiểm khuôn.
- codex-server chỉ nhận header `Host` là `localhost`, `127.0.0.1` hoặc `codex-server.localhost` (chống DNS rebinding). Từ container, app gửi `Host: codex-server.localhost` theo `CODEX_SERVER_HOST_HEADER`, như soul-core.
- HTTP/1.1 thuần qua `tokio` (chỉ `http://`, không TLS, không thêm phụ thuộc). Mã khác 2xx, lỗi kết nối hay quá giờ đều tính là lỗi của việc (thử lại sau).

### Hàng đợi việc AI (`ai_job`, migration `0004`)

- Loại việc và khuôn v1: `word_enrich` (nghĩa tiếng Việt, âm Hán Việt của từ, cảnh báo Hán Việt dễ hiểu sai, 1–2 câu ví dụ có tách thành phần), `kanji_enrich` (nghĩa tiếng Việt, mẹo nhớ, âm Hán Việt khi Unihan không có), `topic_tag` (gắn mỗi từ vào một chủ đề trong danh sách cố định). Khuôn và phần kiểm ở `server/src/ai/schema.rs` (thừa trường cũng là sai khuôn).
- Mỗi `(loại, phiên bản khuôn, đầu vào)` một dòng; có kết quả rồi thì xếp lại không gọi lại. «Soạn lại» (sếp bấm) đặt dòng về chờ. Trạng thái `pending`, `running`, `done`, `failed`; lỗi được xử theo loại (`record_failure` trong `server/src/ai/mod.rs`): codex-server tắt hoặc quá giờ thì chờ lâu dần (`retry_delay`: 2 phút nhân đôi mỗi lần, tối đa 1 giờ), tối đa 20 lần (`MAX_ATTEMPTS`); sai khuôn (lỗi bắt đầu bằng `SHAPE_ERROR_PREFIX`) thì thử sửa một lần sau `SHAPE_RETRY_SECS`, sai lần hai liền thì dừng ở `failed`. Việc có phương án của code (`has_code_fallback`: `coach_*`, `path_units`, `unit_plan`) dừng thì không làm phiền sếp: `StatusCounts.attention` chỉ đếm việc hỏng còn lại, giao diện dùng số này cho huy hiệu và toast; sếp bấm «Thử lại» bằng tay. `JobBrief.subject` (`ai::with_subjects`) ghi tên mục của việc (`item:{id}`) cho thông báo. Khởi động thì việc `running` dở được đặt lại về chờ.
- Tác vụ nền chỉ chạy khi có `CODEX_SERVER_URL`; khoá CSDL không giữ trong lúc chờ AI. Kết quả ghi trong một giao dịch: sai khuôn thì không ghi gì.
- Kiểm máy được: âm Hán Việt của từ phải có số tiếng bằng số chữ Hán và mỗi tiếng nằm trong âm Unihan (hoặc sếp sửa) của chữ đó nếu chữ có âm; từ không có chữ Hán thì không có âm Hán Việt; câu ví dụ ghép các thành phần lại phải ra đúng câu và phải có từ được minh hoạ, đúng cả chữ viết lẫn cách đọc (今日 đọc こんにち không minh hoạ cho 今日【きょう】); trước khi lưu, thành phần đó không được đối chiếu ra một mục khác trong kho.

### Nội dung AI và sửa tay

- Trường mới: từ `meanings_vi` (mảng), `han_viet` (chữ), `han_viet_warning` (chữ rỗng là «không cần cảnh báo»); kanji `meanings_vi`, `mnemonic`, `han_viet_ai` (âm AI điền, trường riêng; màn hình ưu tiên bản sếp sửa, rồi hai nguồn gốc qua `content::han_viet` (KANJIDIC2 chính, Unihan đối chiếu vì lẫn âm Nôm, bảng soát tay `MAIN`), cuối cùng mới tới AI và gắn nhãn «AI điền»; âm của từ do code ghép từ âm chính của từng chữ; AI trả `[]` là «chữ không có âm Hán Việt» và được lưu, trả `null` là «không chắc» nên không lưu gì và màn hình báo «thiếu âm Hán Việt» để sếp bổ sung); câu `text`, `reading`, `translation_vi`, `tokens`, `unmatched`.
- `set_ai_field` chỉ ghi khi trường chưa có hoặc đang là bản AI: không ghi đè dữ liệu gốc hay bản sửa tay. Danh sách trường sửa tay được: `EDITABLE_FIELDS` trong `server/src/content/mod.rs` (`PUT /api/items/{id}/fields/{field}`).
- Câu ví dụ là mục `kind = 'sentence'` (migration `0003` dựng lại `knowledge_item` theo cách 12 bước của SQLite để thêm loại `sentence`, `topic`; bộ chạy migration tắt khoá ngoại cho migration có dòng `-- lingora:foreign_keys_off` và kiểm `foreign_key_check` trước khi commit). Liên kết: `example_of` (câu → từ), `word_in_sentence` (câu → từng từ trong kho, `position` là thứ tự thành phần), origin `ai`. Thành phần nội dung không khớp kho được ghi vào `unmatched` để sếp duyệt. Soạn lại thì câu cũ của AI (chưa sửa tay) được gỡ khỏi từ, câu đã sửa tay giữ lại.
- Chủ đề: danh sách cố định 12 chủ đề + «Khác» (`server/src/content/topic.rs`, chờ sếp duyệt), mục `kind = 'topic'`, liên kết `topic` (từ → chủ đề).

### Bài học, dạng bài, thẻ mới

- Bài học (`lesson`, `lesson_item`, migration `0005`): 10 từ chưa học, chưa nằm trong bài nào, theo cấp (thông dụng trước, theo `sort_rank`) hoặc theo chủ đề. Tạo bài thì xếp việc AI cho từ và kanji. «Thêm vào lịch ôn» tạo thẻ «hiểu nghĩa», «đọc được» và không tính vào giới hạn 10 từ mới mỗi ngày: `plan_pick.kind` (`daily`, `lesson`, `kanji`, `kanji_manual`, `quick`, `recall`), giới hạn ngày chỉ đếm `daily`.
- Dạng bài (luật ở `planner::exercise_for`, không gọi AI): lượt đầu của thẻ là thẻ lật; «hiểu nghĩa» là «chọn nghĩa» khi từ có nghĩa tiếng Việt và đủ 3 phương án nhiễu (nghĩa đầu của từ khác, ưu tiên cùng cấp, thứ tự cố định theo thẻ và số lượt); «đọc được» của từ có chữ Hán là «gõ cách đọc bằng kana»; thẻ `kanji` là «chọn nghĩa» khi chữ có nghĩa tiếng Việt và đủ 3 phương án nhiễu (nghĩa đầu của chữ khác, ưu tiên cùng cấp; nhanxet 14/12/2026: trước đó thẻ kanji luôn là thẻ lật nên trục Kanji ở Tiến bộ đứng ở 0/20); «nhìn nghĩa nhớ từ» xen kẽ thẻ lật với «điền từ vào câu» (xem dưới); còn lại thẻ lật. Máy chủ chấm: đúng → «Được», sai → «Quên»; kana so sau khi đổi katakana sang hiragana và bỏ khoảng trắng. Chưa có bộ đổi romaji.
- Thẻ `recall` («nhìn nghĩa nhớ từ») mở khi thẻ `meaning` và `reading` của từ đều không còn mới và `scheduled_days ≥ 7`. Mỗi ngày mở tối đa `RECALL_UNLOCKS_PER_DAY` thẻ và hẹn từ đầu ngày mai, không chen vào buổi đang học.
- Cách đọc phụ (`content::variant`, 17/12/2026): hai mục cùng chữ viết, cùng mục JMdict, cùng nghĩa (行く いく/ゆく) là một từ. App chỉ dạy cách đọc chính (bảng `MAIN`, không thì cách đọc xếp trước); cách phụ không vào lộ trình, thẻ chưa trả lời của nó được giữ lại (`held_new_items`), và gõ cách nào cũng đúng (`WordView.also_read`).
- Buổi «Ôn tập» dừng ở số thẻ lúc bắt đầu; còn thẻ khác thì mời «Ôn thêm N thẻ», không tự nạp thêm (`web/src/review-session.js`). Lingora Quick dừng ở 5 phút nhưng hỏi nốt mục vừa giới thiệu (`web/src/quick-session.js`).
- Thẻ `kanji`: tự mở tối đa 5 chữ mỗi ngày cho chữ trong từ đang học (thông dụng trước); «Luyện tập chữ này» mở ngay, không tính giới hạn. Gợi ý chữ mới: chữ trong từ N5 hoặc từ đang học, chưa có thẻ, xếp theo số thành phần chung với chữ đã có thẻ; chữ là thành phần của chữ đã có thẻ không được gợi ý và cũng không tự mở thẻ (vẫn thêm được bằng «Luyện tập chữ này»); thành phần không bao giờ thành thẻ hay điều kiện học trước.

### Buổi 5 phút (Lingora Quick)

- «Điền từ vào câu» (`planner::word_cloze`, 16/12/2026, không gọi AI): lượt ôn lẻ của thẻ «nhìn nghĩa nhớ từ» để trống chính từ đó trong một câu ví dụ đã lưu. Đề kèm bản dịch và nghĩa của từ (`Exercise.translation_vi`), vì chỗ trống thường nhận nhiều từ. Không lưu thành bài riêng (`exercise_id` trống): cùng thẻ, cùng số lượt thì ra cùng câu, nên lúc chấm và lúc xin gợi ý dựng lại. Nhận chữ viết hoặc cách đọc của đúng phần nằm trong chỗ trống (あ＿ます nhận あい, 会い). Gõ dạng từ điển của đúng từ đó thì chưa tính là sai: máy chủ trả 422 `wrong_form`, không ghi lượt, nhắc gõ lại. Bỏ câu có chữ của từ lặp lại, câu quá ngắn, dạng chia không suy được cách đọc; từ có từ khác trùng một nghĩa tiếng Việt trong kho thì lật thẻ (gõ từ kia cũng đúng mà máy chấm sai).
- `planner::quick`: cỡ gói = 300 giây ÷ trung bình `response_ms` của 200 lượt gần nhất (mỗi lượt tối đa 60 giây; chưa có dữ liệu thì 12 giây), giới hạn 8–30. Cùng con số này (`seconds_per_card_ms`) dùng cho số phút của Hôm nay, suất mục mới và Forecast Engine; trước 16/12/2026 là trung vị, chỉ bằng nửa thời gian thật (5,2 so với 10,4 giây). Lấp gói theo thứ tự (ticket #54): (1) thẻ đến hạn sớm nhất; (2) mục mới (mục có thẻ chưa ôn lần nào), nhiều mục miễn không quá suất từ mới còn lại của ngày (`roadmap::daily_quota` trừ `picked_on`, tối thiểu 1), kể cả thẻ mới đã đến hạn sẵn như từ của bài vừa thêm vào lịch; nguồn mục mới: từ chưa học đầu tiên của bài đã soạn chưa thêm vào lịch, không có thì từ kế tiếp theo lộ trình nếu ngày còn chỗ; (3) lấp chỗ trống bằng thẻ đã học chưa đến hạn (`memory::learned_not_due`) theo mục đích (`quick::Fill`, nhanxet 14/12/2026: Quick để giữ thói quen, không lấp cho đủ 5 phút bằng mọi giá): «Củng cố» kỹ năng còn lỗ hổng chưa khắc phục (`assessment::weak::open_gaps`, giai đoạn thấp trước); «Phân biệt» một cặp mẫu dễ nhầm đã học mà cả hai chưa ôn trong ngày (`contrast::filler_steps`, không cần lần sai trước, không ghi lần hẹn, đứng đầu gói như bước đối chiếu thường nhưng tính vào cỡ gói); «Vận dụng» thẻ «dùng trong câu» của mẫu có lượt đầu trong `APPLY_DAYS` = 3 ngày; còn lại mới là «Ôn sớm», độ nhớ FSRS thấp nhất trước. Mục đích theo id thẻ ở `Pack::fill` (thẻ «ôn sớm» vẫn ở `Pack::early`), giao diện gắn nhãn (`FillBadge`; cặp phân biệt đã có dòng «Phân biệt với …»). Đây là ôn để củng cố, không phải kiểm chứng trí nhớ dài hạn: lượt đúng chưa qua khoảng nghỉ không làm lỗ hổng thành «đã nhớ» (`GapStage`). Gói vẫn ngắn hơn cỡ ước thì kèm `short_reason`.
- Buổi kế tiếp và phần học trước (nhanxet 14/12/2026): gói chỉ gồm thẻ lấp chỗ thì kèm `fill_note` (`quick::FILL_NOTE`: củng cố và ôn sớm không làm lộ trình ngắn lại). Tổng kết buổi (`SummaryView`) có `next` (`quick::preview`, chỉ đọc: số thẻ đến hạn, số mục mới còn trong suất hôm nay nhưng không quá số mục mới có thật (`new_available`), loại `review`/`new`/`fill`, câu «Buổi tiếp theo: …», `can_learn_ahead` khi chỉ còn củng cố và mục tiêu đã chốt) và `ahead` (`roadmap::ahead_today`: số mục học thêm hôm nay quy ra ngày học theo nhịp mục mới hiện tại, `roadmap::ahead_of`, làm tròn nửa ngày). Màn kết thúc Quick đổi nhãn nút thành «Củng cố thêm 5 phút» khi `next.kind` là `fill` và hiện nút «Học trước bài ngày mai» (`POST /plan/extra`); lời của `add_extra` nói rõ đây là phần kế tiếp của lộ trình, bằng bao nhiêu ngày học, ngày dự kiến tính lại sau khi sếp học các mục đó.
- Thứ tự gói Quick (16/12/2026): thẻ đến hạn và mục mới đứng trước, câu lấp chỗ đứng sau, để dừng giữa chừng thì phần cần học vẫn xong. Thẻ vừa trả lời trong `FILL_REST_MINUTES` (60 phút) không dùng để lấp chỗ, trừ khi không còn thẻ nào khác. `short_reason` nói theo đúng gói: có mục mới thì không nói «hết suất mục mới», còn thẻ vừa ôn thì nói để dành cho lúc khác.
- Thứ tự theo độ nhớ FSRS lúc mở buổi (R = (1 + 19/81 · t/S)^-0.5; thẻ mới tính là khó nhất): ¼ dễ nhất đầu, nhóm khó ở giữa, nhóm dễ kế tiếp ở cuối.
- `study_session` (migration `0006`, module `motivation`), `review_log.session_id`. Tổng kết: số thẻ khác nhau đã ôn, số mục lần đầu ôn trong buổi, số phút (làm tròn lên, mỗi câu tối đa 60 giây), lựa chọn `more` hoặc `done`.

## Việc mốc 3 đã quyết (ticket #32)

### Mẫu ngữ pháp và danh sách nguồn

- Mẫu ngữ pháp là mục `kind = 'grammar'`, `key` = chữ mẫu (ví dụ `〜から`), `jlpt_level` 1–5 và `sort_rank` = thứ tự học trong cấp, đều lấy từ tệp nguồn; AI không bịa danh sách hay cấp độ.
- Tệp nguồn **tuỳ chọn** `grammar/grammar.csv` (`SourcePaths::grammar`), có hàng tiêu đề, cột theo tên (thứ tự tuỳ ý): `pattern`, `level` (`5` hoặc `N5`), `meaning_en`, `source` (hai cột sau không bắt buộc). Dòng hỏng được báo trong `ImportReport.grammar.invalid`, mẫu trùng giữ dòng đầu. Nạp bằng UPSERT: id giữ nguyên, chỉ cập nhật trường gốc, không đụng bản AI soạn, bản sếp sửa, liên kết và thẻ; mẫu rời khỏi tệp thì đánh dấu `retired_at`. Có tệp mà không dòng nào dùng được thì cả lần nạp lỗi (như các nguồn khác); không có tệp thì bỏ qua và trang «Ngữ pháp» báo chưa có mẫu. `IMPORTER_REVISION` tăng 1 → 2 nên cài đặt cũ nạp lại một lần.
- **Nguồn mẫu (ticket #47)**: OpenJLPT (evanclan, CC BY-SA 4.0), `https://raw.githubusercontent.com/evanclan/OpenJLPT/<commit>/data/csv/grammar-n{5..1}.csv`, commit `0d1d3410bec90bd4098a7c72de820543cb4f707c`. `scripts/fetch-sources.sh` tải 5 tệp, kiểm sha256 từng tệp (bắt buộc; ARG `OPENJLPT_COMMIT`, `OPENJLPT_SHA256_N5`…`N1`), `scripts/merge-grammar.sh` gộp thành `grammar/grammar.csv` (`meaning` → `meaning_en`, `source=OpenJLPT`, giữ `id, reading, romaji, formation, example_ja, example_en, tags, notes`) và dòng `grammar: evanclan/OpenJLPT@<commit>` vào `VERSIONS.txt`. Cột `level` của nguồn là `N5`…`N1`. 526 mẫu (N5 81, N4 98, N3 101, N2 123, N1 123), khoá không trùng. Bộ nạp ghi `formation`, `notes`, `example_ja`, `example_en` thành trường gốc (`origin = source`); `grammar_enrich` đưa chúng cho AI làm căn cứ. `IMPORTER_REVISION` 4.
- Khoá mẫu giữ nguyên chữ gốc, kể cả ghi chú `（subject）` (nguồn dùng để phân biệt `〜が（subject）` với `〜が（but）`). Khi so khớp với văn bản, `core_of` bỏ «〜» đầu mẫu và mọi đoạn trong ngoặc `（…）`/`(…)` (ghi chú, hoặc phần có thể bỏ như `〜場合（は）`, `〜(よ)うと思う` → `うと思う`).
- Trường: `pattern`, `meaning_en` (gốc), `meanings_vi` (AI hoặc sếp), `explanation_vi` (AI hoặc sếp; `EDITABLE_FIELDS` có cả hai), `explanation_alt` (cách giảng khác do AI soạn, trường riêng: không bao giờ ghi vào `explanation_vi`).
- Liên kết: `prerequisite` (cần biết trước, tối đa 5 mỗi mẫu, cấm vòng và tự nối, chỉ giữa mẫu ngữ pháp) và `confusable` (dễ nhầm, luôn hai chiều). Origin `ai` hoặc `manual`; AI soạn lại thay các liên kết `ai` của mẫu, giữ liên kết `manual`, và không thêm lại liên kết sếp đã gỡ, dù liên kết đó do AI đề xuất hay do sếp tự thêm (`link_dismissed`; sếp thêm lại thì bỏ dấu gỡ). Mẫu cần biết trước chưa vững chỉ hiện cảnh báo, chưa chặn (bộ xếp lộ trình dùng điều kiện học trước ở Mốc 5). Từ migration `0015` (Grammar Studio, xem dưới), AI không còn tạo `prerequisite`: AI chỉ đề xuất `recommended_before`.
- Bài học ngữ pháp: `lesson.item_kind` (`word` hoặc `grammar`, migration `0007`), 5 mẫu mỗi bài (`GRAMMAR_PER_LESSON`) theo thứ tự học; hàng «học nhanh» chỉ lấy mục của bài từ vựng. «Thêm vào lịch ôn» tạo thẻ `usage` («dùng trong câu»), không tính giới hạn từ mới mỗi ngày.

### Việc AI và khuôn (v1)

| Loại việc | Đầu vào | Kết quả được ghi |
| --- | --- | --- |
| `grammar_enrich` | mẫu, nghĩa tiếng Anh, tối đa 60 mẫu ứng viên (cấp dễ hơn hoặc đứng trước cùng cấp) | `meanings_vi`, `explanation_vi` (20–1000 ký tự), `prerequisite_ids` chỉ chọn trong ứng viên |
| `grammar_exercises` | mẫu và vài mẫu cùng cấp | 3–8 bài, **ít nhất 3 dạng khác nhau**; bài cũ của AI được đặt `retired_at`, bài sếp tạo và bài sếp đã lưu thêm đáp án («tính là đúng và nhớ câu này») giữ nguyên |
| `mistake_analysis` | câu hỏi, đáp án đúng, câu đã trả lời, tối đa 20 mẫu ứng viên | nhóm lỗi, nguyên nhân tiếng Việt, mẫu bị nhầm (chỉ khi nhóm «nhầm hai mẫu») |
| `grammar_contrast` | hai mẫu (id nhỏ trước) và giải thích của hai mẫu | giải thích so sánh, 2–4 bài đối chiếu có bài cho cả hai mẫu |
| `grammar_reexplain` | mẫu, giải thích cũ, nhóm lỗi, nguyên nhân 3 lần sai gần nhất | `explanation_alt` |
| `grammar_gloss` | lô tối đa 25 mẫu (`id`, mẫu, cấp, nghĩa tiếng Anh, cờ `need_meaning`, ghi chú tiếng Anh trong ngoặc nếu có) | `{"glosses": [{id, meaning_vi, label_vi}]}`: mỗi id trả lời đúng một lần, không id lạ; `meaning_vi` (≤ 80 ký tự, không rỗng) khi mẫu cần nghĩa; `label_vi` (≤ 40 ký tự, không rỗng) khi khoá có ghi chú chưa dịch, ngược lại phải `null`; sai một mẫu thì bỏ cả lô |

Mọi kết quả qua `deny_unknown_fields` và kiểm riêng trong `server/src/ai/schema.rs`; sai thì bỏ cả kết quả, không lưu nửa vời. Khoá chống gọi lại: `(loại, phiên bản, input_key)` với `input_key` = `item:{id}`, `mistake:{id}`, `pair:{nhỏ}:{lớn}`, `item:{id}:{nhóm lỗi}`, và `ids:{id,id,…}` (id tăng dần) cho `grammar_gloss`.

### Dịch nhanh danh sách ngữ pháp (`grammar_gloss`, `server/src/ai/gloss.rs`)

- Danh sách «Ngữ pháp» (526 mẫu) ban đầu chỉ có chữ tiếng Anh của OpenJLPT: nghĩa ngắn `meaning_en` và ghi chú trong ngoặc của khoá (`〜が（subject）`). Việc `grammar_gloss` dịch **chỉ hai thứ đó** theo lô (`BATCH` = 25 mẫu một việc, rẻ hơn `grammar_enrich` rất nhiều). Giải thích đầy đủ và bài tập vẫn soạn lười (`grammar_enrich`, `grammar_exercises`) khi mẫu được đề xuất hoặc mở ra.
- Trường mới, luôn origin `ai`, ghi bằng `set_ai_field` (không ghi đè dữ liệu gốc hay bản sếp sửa tay): `gloss_vi` (nghĩa ngắn) và `label_vi` (tiếng Việt của ghi chú trong ngoặc). Không dùng `meanings_vi` để `prefetch` không tưởng mẫu đã soạn xong mà bỏ qua `grammar_enrich`. Mẫu đã có `meanings_vi` (AI soạn kỹ, dữ liệu gốc hay sếp sửa) thì không ghi `gloss_vi`. Không có migration: `item_field` đã đủ. `gloss_vi` và `label_vi` không nằm trong `EDITABLE_FIELDS`; sếp sửa nghĩa bằng `meanings_vi` ở trang mẫu và bản đó thắng trong danh sách.
- «Ghi chú» (`content::grammar::label_of`) là đoạn trong ngoặc ở **cuối** khoá có chữ cái Latin (`subject`, `place of existence`); ngoặc chỉ có chữ Nhật (`〜場合（は）`) hay nằm giữa mẫu không phải ghi chú.
- Một mẫu «cần dịch» khi (có `meaning_en` mà chưa có `meanings_vi` lẫn `gloss_vi`) hoặc (có ghi chú mà chưa có `label_vi`). Mẫu không có `meaning_en` thì không có gì để dịch.
- Xếp việc chỉ ghi hàng đợi, không gọi AI: `POST /api/grammar/translate` thân `{level: 1..5 | null}` (`null` là «Tất cả»; cấp ngoài 1–5 → 400) xếp lô cho mẫu của bộ lọc còn cần dịch và chưa nằm trong việc đang chờ hoặc chạy (việc đã xong thì mẫu đã có trường nên không xếp lại; việc dừng ở `failed` cùng lô được đặt về chờ). Trả `{queued, already, total, remaining, ai_enabled, translation}`: `queued` mẫu vừa xếp, `already` mẫu còn cần dịch nhưng đã nằm trong việc đang mở, `total` số mẫu của bộ lọc, `remaining` mẫu chưa xếp được vì chạm giới hạn (`MAX_JOBS_PER_REQUEST` = 24 việc mỗi lần, tổng việc đang mở `MAX_OPEN_JOBS` = 60). Lỗi và thử lại như mọi việc khác (15 phút, tối đa 20 lần).
- Tiến độ: `GET /api/grammar` thêm cho từng mẫu `meaning_vi` (`meanings_vi` tối đa hai nghĩa đầu, không thì `gloss_vi`), `label_en`, `label_vi`, và `translation: {all, levels: [{level, ...}], open_jobs}` với mỗi nhóm `{total, translated, pending, in_flight, failed}` (đếm theo cả kho, không theo `?level=`); `GET /api/grammar/translate` trả riêng phần tiến độ (kèm `ai_enabled`) cho giao diện hỏi nhẹ tay khi còn việc đang chạy. `GET /api/grammar/{id}` thêm `gloss_vi`, `label_vi` (kèm origin).
- Soạn trước (`planner::prefetch`): mẫu sắp đề xuất còn cần dịch được xếp thêm một lô `grammar_gloss` (không tính vào `MAX_OPEN` của việc soạn kỹ), để sếp ít khi thấy tiếng Anh.
- Giao diện: hiện tiếng Việt khi có, tiếng Anh kèm dấu «EN» khi chưa dịch; một dòng chú thích chung với nhãn «Lingora Coach soạn» thay cho nhãn trên từng thẻ.

### Dịch nhanh nghĩa từ (`word_gloss`, `server/src/ai/word_gloss.rs`)

- Kho có ~8.300 từ JLPT nhưng chỉ từ tới lượt học mới được `word_enrich` soạn tiếng Việt; từ khác chỉ có nghĩa tiếng Anh của JMdict. Việc `word_gloss` dịch **một nghĩa ngắn** (≤ 60 ký tự) theo lô (`BATCH` = 25 từ, tối đa 3 nghĩa tiếng Anh gửi đi mỗi từ), rẻ hơn `word_enrich` nhiều; không Hán Việt, không câu ví dụ.
- Trường ghi: `gloss_vi`, origin `ai`, qua `set_ai_field` (không ghi đè dữ liệu gốc hay bản sếp sửa). Từ đã có `meanings_vi` thì không ghi. Không ghi `meanings_vi`, để `prefetch` vẫn xếp `word_enrich` khi từ tới lượt học. Thứ tự nghĩa hiện: `meanings_vi` → `gloss_vi` → `meanings_en` (`item_label`, `content::word_gloss` của từ hỗ trợ, `WordView.gloss_vi`).
- Phần kiểm: mỗi id đúng một lần, không id lạ, không rỗng, không quá dài, không chép lại nghĩa tiếng Anh, không có chữ Nhật; sai một từ thì bỏ cả lô.
- Xếp việc lúc GET, chỉ ghi hàng đợi (như `prefetch::enqueue_shown`): `GET /api/kanji/{ch}` cho các từ của danh sách «Học một chữ, hiểu nhiều từ»; hàng đợi ôn (`present_card`) cho từ hỗ trợ còn nghĩa tiếng Anh. Khoá `ids:{…}`; từ đang nằm trong việc chờ, chạy hay đã lỗi thì không tự xếp lại; tổng việc đang mở `MAX_OPEN_JOBS` = 20.
- Giao diện trang chữ Hán (`kanji-view.js`): nghĩa tiếng Anh in nghiêng kèm «tiếng Anh · đang chờ dịch»; dòng «Tần suất» ghi «hạng N / 2.500 · chữ hay gặp trên báo» (trường `freq` của KANJIDIC2: thứ hạng trong 2.500 chữ hay gặp nhất trên báo, hạng 1 là gặp nhiều nhất; chữ ngoài nhóm này không có hạng).

### Dạng bài cố định (`content::exercise`, bảng `exercise`)

- Bảy dạng (bốn dạng đầu, thêm ba dạng của Grammar Studio ở mục dưới), JSON gắn nhãn `type`: `choice` (đúng 3 phương án nhiễu, các phương án khác nhau), `cloze` (đúng một chỗ trống `＿＿`, 1–5 đáp án, `readings` chỉ kana), `matching` (3–5 cặp, mỗi vế duy nhất), `ordering` (3–8 mảnh khác nhau ghép lại đúng câu, `alt_orders` là hoán vị). Bài nào cũng có `hint_vi` (gợi ý tiếng Việt). AI không vẽ giao diện: giao diện dựng theo `type` (`ExerciseBody.svelte`).
- Máy chủ chấm ngay, không gọi AI (`assessment::grade_exercise`). Điền chỗ trống đúng khi trùng một đáp án, một cách đọc kana hoặc một đáp án sếp đã thêm sau khi chuẩn hoá (katakana → hiragana, bỏ khoảng trắng và dấu câu). Sắp xếp câu đúng với thứ tự mẫu, thứ tự AI kèm hoặc thứ tự sếp đã lưu. Hai chữ Hán và kana khác nhau chỉ được coi là cùng một đáp án khi AI kèm cách đọc.
- Bản gửi giao diện (`public_view`) không chứa đáp án; mảnh câu giữ `index` đúng mẫu, giao diện gửi lại dãy `index` theo thứ tự đã xếp.
- Dạng bài trong lượt ôn của thẻ `usage` (`planner::usage_exercise`): có câu kiểm tra lại đến hạn thì hỏi câu đó (ưu tiên bài đối chiếu); ngược lại xoay vòng các dạng bài mẫu đang có theo số lượt ôn của thẻ (kể cả lượt đầu, vì bài ngữ pháp không có mặt sau để lật khi đã có bài); mẫu chưa có bài thì thẻ lật.

### «Tính là đúng» (`review_override`, `review_log.card_before`)

- `review_log` vẫn chỉ thêm. Mỗi lượt lưu ảnh chụp lịch của thẻ ngay trước đó (`card_before`). «Tính là đúng» ghi thêm một dòng `review_override` rồi xếp lại lịch của thẻ như thể lượt đó đã trả lời «Được» ngay từ đầu (tính từ ảnh chụp), không tạo lượt mới.
- Chỉ sửa được lượt **mới nhất** của thẻ và chỉ lượt bị chấm «Quên» hoặc «Khó»; từ chối bằng 409 với `code` = `not_latest`, `already_overridden`, `not_wrong` hoặc `no_snapshot` (lượt ghi trước migration `0007` không có ảnh chụp). Lý do: sau lượt khác, lịch đã đi xa hơn và dựng lại sẽ sai.
- Sửa xong thì dòng `mistake` thành `cancelled`, lỗi đã đếm được rút lại, câu kiểm tra lại hẹn từ lỗi đó bị huỷ; kết quả phân tích AI đến muộn cho dòng đã sửa thì bỏ qua. Với điền chỗ trống và sắp xếp câu, tuỳ chọn «nhớ câu này» lưu câu trả lời vào `exercise_answer` (origin `manual`) nên lần sau được chấm đúng.
- Thống kê thời gian và độ vững dùng mức đã sửa (`logs_of_session` lấy `COALESCE(new_rating, rating)`).
- «Em đoán thôi» (`POST /api/logs/{id}/guessed`, `memory::mark_guessed`, migration `0025`): chiều ngược lại, cho câu máy chấm đúng (không phải thẻ lật, chưa «Quên»). Ghi `review_override` với `new_rating = 1`, `kind = 'guessed'` (bản «tính là đúng» là `count_correct`), xếp lại lịch như lượt «Quên» từ ảnh chụp; không ghi câu sai. Cùng luật lượt mới nhất; lượt đã «Quên» trả 409 `not_remembered`.

### Học từ lỗi sai (`mistake`, `item_error`, `recheck`)

- Trả lời sai một bài tự chấm thì **cùng giao dịch** ghi: lượt trả lời, dòng `mistake` (`pending`) và việc `mistake_analysis` (và, nếu có, đóng câu kiểm tra lại vừa hỏi). Máy chủ không chờ AI; codex-server tắt thì dòng lỗi vẫn có, phân tích chạy khi AI trở lại.
- Nhóm lỗi cố định (`assessment::CATEGORIES`): `meaning` (nhầm nghĩa), `reading`, `particle`, `conjugation`, `confusable` (nhầm hai mẫu), `word_order`, `other`. Kết quả phân tích ghi vào dòng lỗi và đếm vào `item_error (item_id, category, count)`.
- Nhầm hai mẫu (`confusable`): hai mẫu nối «dễ nhầm» hai chiều (trừ khi sếp đã gỡ), xếp việc `grammar_contrast`, hẹn `recheck` vào **ngày địa phương kế tiếp** của lúc sai (`planner::local_day`); mỗi cặp chỉ một lần hẹn đang mở (chỉ mục `recheck_open`). Hẹn tới ngày thì thẻ `usage` của mẫu được đưa vào hàng ôn và lượt ôn hỏi bài đối chiếu (chưa soạn xong thì hỏi lại câu gốc đã sai); hỏi xong, đúng hay sai, thì đóng lần hẹn. Gói Lingora Quick lấy câu hẹn theo cùng quy tắc (`planner::recheck_cards`, kể cả khi lịch FSRS của thẻ chưa đến hạn). «Tính là đúng» cho lỗi nhầm hai mẫu thì huỷ lần hẹn và gỡ liên kết `ai` của cặp đó, trừ khi sếp đã tự nối hoặc còn một lỗi khác đã phân tích làm căn cứ; việc soạn bài đối chiếu đang chờ kiểm lại liên kết trước khi lưu.
- Sai cùng một nhóm lỗi đủ 3 lần (`profile::REEXPLAIN_AFTER`) thì xếp đúng một việc `grammar_reexplain` cho (mẫu, nhóm); kết quả vào `explanation_alt`, giải thích gốc và bản sếp sửa không bị đụng.

### API mới

`GET /api/grammar[?level=]`, `GET /api/grammar/{id}`, `POST /api/grammar/{id}/schedule|regenerate`, `POST /api/grammar/{id}/links` và `/links/remove` (thân `{kind, target_id}`; 409 `prerequisite_cycle`, `too_many_prerequisites`), `POST /api/logs/{id}/override` (thân luôn là JSON `{save_answer}`), `GET /api/mistakes`. `POST /api/cards/{id}/answer` (cả trang mẫu lẫn lượt ôn đều dùng; trang mẫu chỉ cho làm bài khi mẫu đã trong lịch ôn) nhận thêm `exercise_id`, `recheck_id`, `order`, `pairs` và trả thêm `mistake_id`; `POST /api/lessons` nhận `grammar_level`.

### Grammar Studio (Coach đợt 5, migration `0015`)

- Loại liên kết (`content::LINK_*`, bảng `link` chung):

  | Loại | Nghĩa | Ai tạo | Chặn lộ trình |
  | --- | --- | --- | --- |
  | `prerequisite` | Cần biết trước | sếp thêm hoặc xác nhận | có |
  | `recommended_before` | Nên học trước | AI đề xuất (`grammar_enrich`) hoặc sếp | không, chỉ nhắc |
  | `related` | Liên quan | AI gợi ý (`grammar_lesson`, tối đa 5) hoặc sếp | không |
  | `extension` | Mở rộng | AI gợi ý (`grammar_lesson`, tối đa 3) hoặc sếp | không |
  | `confusable` | Dễ nhầm | AI hoặc sếp, hai chiều | không |
  | `personal_confusion` | Sếp từng nhầm | code, từ lỗi thật đã phân tích, hai chiều | không |

  - Migration `0015` chuyển mọi `prerequisite` có origin `ai` sang `recommended_before` và chép dấu gỡ sang loại mới.
  - Sếp thêm `prerequisite` cho một cặp đang là `recommended_before` thì dòng đề xuất bị bỏ: sếp đã xác nhận.
  - Cấm vòng: `prerequisite` xét riêng loại đó; `recommended_before` xét cả hai loại.
  - AI chỉ thay liên kết `ai` của đúng loại đó. AI không thêm cặp sếp đã gỡ, cặp đã có, hay cặp đã là `prerequisite`.
- Trường mới của mẫu (`item_field`, ghi bằng `set_ai_field`, không ghi đè bản sửa tay):
  - `lesson`: bài giảng có cấu trúc, JSON khuôn `grammar_lesson`.
  - `lesson_alt`: cách giảng khác.
  - `groups`: JSON mảng mã nhóm, có trong `EDITABLE_FIELDS` dạng `Groups`; chỉ nhận mã trong `content::grammar::GROUPS`.
- `grammar_lesson` v1 (`server/src/ai/lesson_schema.rs`). Đầu vào gồm:
  - mẫu, nghĩa, dữ liệu gốc;
  - giải thích cũ (giữ đúng ý);
  - tối đa 24 mẫu ứng viên (`confusion_candidates`);
  - với cách giảng khác: `avoid_skill` và lý do.

  Kết quả: `{skill, objective_vi, groups, blocks, related_ids, extension_ids}`.
  - `skill` là một Pedagogy Skill trong `server/science/methods.json` (`teaching_skills`).
  - 3–6 khối khác nhau thuộc 9 khối cố định: `core`, `formula`, `examples`, `comparison`, `pitfall`, `direction`, `timeline`, `logic`, `conjugation`.

  Phần kiểm:
  - Khối đầu là `core`; phải có `examples` và ít nhất một khối chính của cách dạy.
  - Mỗi trường có giới hạn ký tự riêng.
  - Câu ví dụ chứa phần lõi của mẫu: cho phép đuôi đã chia (`pattern_needles`). Các mảnh `parts` ghép lại phải đúng nguyên câu.
  - Bảng so sánh có chính mẫu đang học, mẫu khác chỉ lấy trong ứng viên; code điền chữ mẫu.
  - Sơ đồ hướng chỉ trỏ tới nút có thật. Dòng thời gian có `now_index` hợp lệ. Khối logic có ít nhất hai vai. Bảng chia có dạng khác dạng gốc.
  - Cách giảng khác không được trùng cách dạy cũ.
- Xếp việc `grammar_lesson`:
  - Lười: `POST /grammar/{id}/learn` hoặc «Soạn lại», khoá `item:{id}`. Không soạn trước hàng loạt cho tới khi so xong model (bộ mẫu `tests/fixtures/ai_probe/grammar_lesson.json`, chạy bằng `ai_probe`).
  - Cách giảng khác (`ai::enqueue_lesson_alt`, khoá `item:{id}:alt`): sai cùng nhóm lỗi đủ `REEXPLAIN_AFTER` lần trên mẫu đã có `lesson` thì xếp việc này thay cho `grammar_reexplain`. Mỗi sự kiện chỉ một việc AI.
- Phương pháp khoa học của bài giảng do code suy từ khối (`coach::methods::lesson_methods`), không theo lời AI khai:
  - `examples` → `worked-examples`;
  - `comparison` → `case-comparison`;
  - `direction`, `timeline`, `logic`, `conjugation` → `multimedia-learning`.

  Coach chỉ kể các phương pháp này là «đã áp dụng» khi sếp đã làm thử hoặc đã thêm vào lịch ôn một mẫu có bài giảng (`ai::studied_lesson_methods`).
- `grammar_group` v1 (`server/src/ai/group_tag.rs`):
  - Lô 30 mẫu chưa có nhóm, chỉ xếp khi sếp bấm (`POST /api/grammar/groups`; `GET` trả tiến độ).
  - Mỗi mẫu 1–3 mã nhóm, đủ mọi id; sai một mẫu thì bỏ cả lô.
- Ba dạng bài mới, chấm bằng đáp án đã lưu:
  - `correction`: câu sai chia mảnh, đúng một mảnh sai, `answers` là cách sửa; trả lời `{piece, typed}`, `given` = «mảnh → chữ sửa».
  - `conjugation`: `base`, `form_vi`, `answers`, `readings`; trả lời `{typed}`.
  - `situation`: câu hỏi tiếng Việt, một tình huống đúng, 1–3 tình huống nhiễu; trả lời `{choice}`.
- Làm thử (`assessment::practice`, bảng `practice_attempt`): `POST /api/grammar/{id}/practice` thân `{exercise_id, response_ms, choice|typed|order|pairs|piece}`.
  - Máy chủ chấm và ghi lượt làm thử.
  - Không có thẻ, không có `review_log`, không có `mistake`, không gọi AI.
  - Trang mẫu luôn làm bài qua đường này. Lượt ôn vẫn đi qua `POST /api/cards/{id}/answer`.
- `GET /api/grammar/{id}` thêm:
  - `lesson`, `lesson_alt`: kèm `origin` và `methods`;
  - `lesson_job`, `lesson_alt_job`;
  - `groups` (mã và nhãn), `groups_origin`;
  - `recommended`, `related`, `extension`;
  - `confusables[].personal`;
  - `practice: {attempts, correct, exercises_correct, last_at}`.
- `GET /api/grammar` thêm:
  - cho từng mẫu: `has_lesson`, `groups`, `core` (giao diện gom các cách dùng cùng lõi);
  - `groups` (danh sách nhóm cố định) và `grouping` (tiến độ).
- Model soạn bài giảng (migration `0016`): mức riêng `grammar_lesson` = `gpt-6-sol` / `medium`, sếp chọn sau benchmark ngày 11/12/2026 (kết quả trong lịch sử git của `docs/coach-plan.md`, Đợt 5, bản `a3fa310`). `INSERT OR IGNORE`, nên mức sếp đã đặt được giữ; đổi sang `gpt-6.2-sol` trong màn cài đặt AI khi codex-server gọi được model đó.

- Câu đúng nhưng lệch mục tiêu (migration `0019`): `assessment::answer_on_target` với bài điền chỗ trống và chia động từ: câu trả lời phải chứa `answers[0]` (đáp án mẫu) hoặc `readings[0]`, hoặc trùng một đáp án sếp thêm tay; dạng khác luôn đúng mục tiêu. `Verdict.on_target`. Lượt ôn đúng mà lệch mục tiêu bị hạ từ “Tốt”/“Dễ” về “Khó” (`Graded.off_target`, `AnswerResponse.off_target`); lượt làm thử ghi `practice_attempt.off_target = 1` và `practice::attempts` (bằng chứng của Radar) bỏ các lượt đó.

### Knowledge Radar (vòng sau đợt 5, migration `0018`)

Module `planner::radar`; chạy bằng code, không gọi AI. Kế hoạch và lý do: lịch sử git của `docs/coach-plan.md` (mục «Knowledge Radar MVP», bản `a3fa310`).

- Câu thăm dò dùng chung bảng `probe` (cột mới `purpose`: `verify` như cũ, `explore` cho phần chưa học). `planner::review_queue` thêm `radar::explore_count(số thẻ)` câu (khoảng 5%, 1–2) sau câu dò «đã biết». `probe::answer` không đưa mục vào lịch học khi câu thăm dò sai; `probe::results` (dùng để tính lỗ hổng) chỉ đọc câu `verify`.
- Bằng chứng của một mục chưa có trạng thái (`radar::Evidence`: lúc, nguồn, loại `weak::Evidence::of_exercise` nhận diện hay tự nhớ, kỹ năng, có gợi ý, đúng): câu thăm dò đã trả lời và lượt làm thử (`assessment::practice::attempts`, lượt đầu của từng bài trong ngày). `radar::occasions` đếm lần đúng không gợi ý cách nhau từ `weak::RETENTION_MIN_HOURS` giờ kể từ lần sai gần nhất; `radar::needed` là 2 khi có tự nhớ, 3 khi chỉ nhận diện; `radar::enough` cần thêm ít nhất một câu thăm dò. `radar::stage_of` tách mới mở bài, đã tiếp cận, đã tự nhớ, đang học, biết từ trước, thành thạo. `radar::after_evidence` chạy trong giao dịch của `POST /api/probes/{id}/answer` (câu `explore`) và `POST /api/grammar/{id}/practice`; đủ điều kiện thì gọi `profile::mark_known`, lưu căn cứ và ngày dự kiến trước, sau (`roadmap::roadmap_eta`) vào `radar_confirm`, đóng lời kể (`radar_claim.status = verified`). Câu thăm dò sai đặt lời kể đang mở thành `not_yet`. Lỗi mới ở mục đã xác nhận: `radar::after_error` (làm thử sai) và câu dò `verify` sai gọi `probe::reopen_item` rồi `radar::note_reopened` (`radar_confirm.reopened_at`); mục không do Radar xác nhận chỉ mở lại qua câu dò như cũ.
- Lời kể: `radar_claim` (chỉ ghi từ trường `external` của Chat với Coach, sau phần kiểm `chat_schema::check_external`). Mục đã có trạng thái hoặc đã có lời kể đang mở thì không ghi.
- Thông báo: `radar::notice` (điều kiện trong kế hoạch; `days_saved` là tổng chênh lệch simulator của từng lần xác nhận, chỉ có từ `living::MIN_SHIFT_DAYS` ngày trở lên, và chỉ khi đó lời mới nói lộ trình ngắn lại; ngày nêu ra là ngày đang hiện ở Lộ trình, lấy từ ảnh chụp hôm nay), đóng bằng `POST /api/radar/notice/dismiss` (đặt `radar_confirm.notified_at`, thêm dòng `radar_notice`).
- API: `GET /api/radar` trả `stats` (câu thăm dò 14 ngày), `claims`, `pending`, `confirmed` (tối đa 20, kèm `confirmed_total`), `reopened` và `notice`; mỗi mục có `stage`, `stage_label`. `ProbeOutcome` thêm `purpose`, `radar_confirmed`; `ProbeCard` thêm `purpose`; lời đáp làm thử thêm `radar_confirmed`, `radar_reopened`.
- `lesson_open` ghi mỗi lần «Bắt đầu học» (`POST /api/grammar/{id}/learn`); `ai::studied_lesson_methods` tính mẫu có `lesson_open` hoặc lượt làm thử.

### Reading Studio (Coach đợt 6)

- Khuôn `reading_passage` v2 (`server/src/ai/schema.rs`, `validate_reading`), dùng chung cho `progress_evidence` (cũng lên v2):

  ```json
  {
    "title": "…",
    "sentences": [{"ja": "…", "vi": "…", "words": [{"surface": "食べました", "base": "食べる", "reading": "たべました"}]}],
    "questions": [{"type": "choice", "stem": "…", "hint_vi": "…", "correct": "…", "distractors": ["…", "…", "…"]}],
    "evidence": [0, 2]
  }
  ```

  - 1–24 câu, mỗi câu tối đa 120 ký tự, bản dịch tối đa 300 ký tự.
  - Các câu ghép lại (bỏ khoảng trắng) phải đúng đoạn văn. Bài `learned`: đoạn văn chính là các câu ghép lại, vẫn 150–400 ký tự, đủ mọi mục đã gửi; `passage` nếu có phải trùng. Bài `document`: không được trả `passage`, các câu phải chép nguyên văn đoạn trích.
  - `words`: tối đa 16 từ một câu, đúng thứ tự xuất hiện; cách đọc chỉ gồm kana (katakana đổi sang hiragana). Từ sai khuôn bị bỏ riêng, không bỏ cả bài.
  - `evidence`: đúng một chỉ số câu cho mỗi câu hỏi.
  - `translation_vi` cả đoạn không bắt buộc; thiếu thì ghép từ bản dịch từng câu.
- Lưu (migration `0017`): `reading_passage.sentences` (JSON các câu, NULL với bài v1), `reading_question.evidence` (chỉ số câu, NULL với bài v1). Ghi bằng `content::reading::store_structure` ngay sau `insert_passage`; bài đã có cách tách câu thì giữ nguyên.
- `GET /api/reading/next`: `passage.sentences` (NULL với bài v1) kèm từ đã tra lúc phục vụ (`content::reading::lookup_word`: mục trong kho trước, nghĩa tiếng Việt nếu có, không thì nghĩa tiếng Anh; không có trong kho thì JMdict); `mark` = `focus` (mục bài này dùng), `learned` (mục có thẻ ôn) hoặc rỗng. `passage.grammar`: mẫu ngữ pháp của bài hoặc đã có thẻ ôn mà phần lõi có trong đoạn văn (nhận cả biến âm て/た → で/だ). Chỉ đọc, không tạo thẻ, không gọi AI.
- `POST /api/reading/{id}/answer` trả thêm `evidence: [{question_id, sentence}]` (rỗng với bài v1). Lượt làm ghi như cũ.
- Giao diện (`web/src/screens/Reading.svelte`, phần tính ở `web/src/reading-view.js`): chế độ Học và Luyện thi lưu ở `localStorage`; Luyện thi không furigana, không tra, không dịch, có đồng hồ (chỉ ở giao diện, không gửi máy chủ ngoài `response_ms` như cũ).

### Quản trị AI (Coach đợt 6)

- `#/ai` chỉ còn phần người học của Lingora Coach; phần kỹ thuật nằm ở `#/ai-admin` (`web/src/screens/AiAdmin.svelte`). `#/ai/<trạng thái>` cũ mở `#/ai-admin/<trạng thái>`.
- `GET /api/ai/stats` (`ai::stats::by_kind`): theo loại việc: `total`, `done`, `failed`, `open`, `regenerations` (số lần «Soạn lại» một việc đã xong: `enqueue` với `force` trên việc `done`), `calls` (tổng lần gọi AI, `ai_job.total_attempts` tăng mỗi lần nhận việc, không đặt lại khi soạn lại hay thử lại), `retries` (= `calls` − số việc đã chạy − `regenerations`), `median_ms` (trung vị `duration_ms` của việc đã xong). Migration `0017` gán `total_attempts = attempts` cho việc cũ.

### Chọn model, theo dõi hàng đợi (mục #40, migration `0010`)

- Bảng `ai_setting`: dòng `kind = '*'` là mức chung, dòng khác là effort riêng của một loại việc (cột `model` NULL: model luôn theo mức chung). Cài đặt đọc lại mỗi lần nhận việc nên đổi xong có hiệu lực ngay; việc đã xong không chạy lại (không đổi `schema_version`), chỉ «Soạn lại» mới chạy với cài đặt mới.
- `ai_job` thêm `model`, `reasoning` (ghi lúc nhận việc) và `duration_ms` (thời gian chờ codex-server, ghi cả khi lỗi). Việc chạy trước migration để NULL.
- API: `GET/PUT /api/ai/settings` (giá trị lạ → 400), `GET /api/ai/health`, `GET /api/ai/jobs[?status=&limit=]`. Route ở `server/src/http/coach.rs`.
- `cargo run --bin ai_probe`: gọi model thật với bộ mẫu `server/tests/fixtures/ai_probe/`, dùng lại lời nhắc và phần kiểm khuôn (không mở CSDL). Kết quả đánh giá ở `docs/ai-quality.md`.

### Chưa kiểm được ở ticket này

Máy làm ticket không có Rust toolchain, Docker lẫn trình duyệt: mã Rust chưa biên dịch, chưa chạy `cargo test`; giao diện Svelte chưa build (chỉ chạy được `node --test` cho phần logic) và chưa xem trên điện thoại; giao thức codex-server vẫn là giả định của Mốc 2; chất lượng giải thích và bài tập tiếng Việt của AI chưa đánh giá được (mục #40 đã gọi model thật và đánh giá ban đầu, xem `docs/ai-quality.md`).

## Việc mốc 4 đã quyết (ticket #33)

### Nhập tài liệu (`content::document`, migration `0008`)

- Tài liệu là mục `kind = 'document'` (migration dựng lại bảng `knowledge_item` để thêm loại này) kèm dòng `document` (tên, nguồn `paste` / `text` / `pdf`, tên tệp, chữ đã chuẩn hoá, số ký tự). Nhập lại đúng chữ đó thì dùng lại tài liệu cũ.
- Ba cách nhập: dán chữ; tệp chữ **giải mã ở trình duyệt** (`web/src/text-decode.js`: BOM, rồi UTF-8 → Shift_JIS → EUC-JP bằng `TextDecoder` chế độ `fatal`, nhiều cách cùng giải được thì chọn bản giống tiếng Nhật nhất), máy chủ chỉ nhận chữ; PDF gửi nguyên tệp tới `POST /api/documents/pdf`, máy chủ gọi chương trình ngoài `pdftotext` (biến `PDFTOTEXT_BIN`, mặc định `pdftotext`; tối đa 20 MB, 60 giây). Không có chương trình thì trả **501 `pdf_unsupported`** và giao diện hướng dẫn dán chữ; PDF ảnh quét (không có lớp chữ) trả 422 `pdf_no_text`; PDF hỏng 422 `pdf_failed`.
- **Dockerfile chưa đổi**: muốn đọc PDF trong container cần thêm gói `poppler-utils` (và `poppler-data` cho phông CJK) vào ảnh chạy — chờ sếp duyệt việc thêm gói.
- Chuẩn hoá: bỏ BOM, `\r\n` → `\n`, bỏ ký tự điều khiển, gộp dòng trống; PDF ghép thêm các dòng bị ngắt giữa câu. Giới hạn **100 000 ký tự** (quá thì 413 `too_long`). Chia đoạn khoảng 1 200 ký tự, cắt ở cuối câu (`document_chunk`).

### Rút từ và mẫu (`doc_extract` v1) — AI đề xuất, app quyết

| Loại việc | Khoá | Đầu vào | Kết quả được ghi |
| --- | --- | --- | --- |
| `doc_extract` | `doc:{tài liệu}:chunk:{đoạn}` | chữ của đoạn, tối đa 40 mẫu trong kho có lõi xuất hiện trong đoạn (`grammar::candidates_in_text`) | mỗi từ `{surface, written, reading}`; id mẫu chỉ trong danh sách gửi kèm; mẫu ngoài danh sách (chỉ để biết) |
| `doc_item_enrich` | `item:{mục}:doc:{tài liệu}` | chữ của mục, tối đa 3 câu nguyên văn tài liệu có chứa mục | nghĩa tiếng Việt theo ngữ cảnh; 1–2 câu ví dụ, **ít nhất một câu đúng nguyên văn tài liệu**; với mẫu thêm 2–4 bài thuộc bốn dạng cố định |
| `reading_passage` | `learned:{id,…}` hoặc `doc:{t}:chunk:{đ}:x:{k}` | xem phần đọc hiểu | bài đọc và 2–3 câu hỏi chọn đáp án |

- `surface` không có nguyên văn trong đoạn thì bỏ từ đó (`dropped`); id mẫu ngoài danh sách hoặc cách đọc không phải kana thì bỏ cả kết quả.
- **App** đối chiếu từng từ với bảng tra JMdict `dict_form (written, reading, seq, common, meanings_en)`, dựng lại mỗi lần nạp dữ liệu gốc (mọi cặp chữ viết × cách đọc áp dụng, và mỗi cách đọc kana; `IMPORTER_REVISION` 2 → 3 nên cài đặt cũ nạp lại một lần). Kết quả: `match`; `reading_mismatch` (chữ viết có, cách đọc khác: nhận thì theo cách đọc của từ điển); `not_found` (không thêm được). Mẫu: `listed` (thêm được) hoặc `unlisted` (chỉ hiện).
- Màn duyệt (`#/document/{id}`) chia nhóm: khớp từ điển, cách đọc khác từ điển, đã có trong kho (mục đã có trạng thái học: chọn thì chỉ ghi nguồn), mẫu ngữ pháp, không có trong từ điển, mẫu ngoài danh sách.

### Nhận vào kho (`planner::document::accept_document_candidates`)

- Từ chưa có trong kho thì tạo theo JMdict: `jlpt_level` để trống, `source_ref = jmdict:{seq}`, trường gốc `written`, `reading`, `meanings_en`, nối kanji có trong kho. Nạp lại dữ liệu gốc **không** đánh dấu `retired_at` các từ đã nối với tài liệu.
- Từ vừa tạo theo JMdict và mẫu chưa đụng tới (mẫu luôn có sẵn trong danh sách): bắt đầu học, tạo thẻ như bài học (từ: «hiểu nghĩa», «đọc được»; mẫu: «dùng trong câu»), ghi `plan_pick` loại `document` — **không tính** vào giới hạn từ mới mỗi ngày; xếp `word_enrich` / `grammar_enrich` như bài học và `doc_item_enrich`.
- Từ đã có trong kho (kể cả từ JLPT chưa học), mẫu đã có trạng thái học, mục không còn trong dữ liệu gốc: **chỉ nối** `source_document` (origin `manual`), không tạo thẻ, không đổi lịch ôn hay dữ liệu học; vẫn xếp `doc_item_enrich` (trừ mục không còn trong dữ liệu gốc).
- Trang tài liệu cho xem câu ví dụ và tài liệu nguồn của từ đã có trong kho («Xem ví dụ và nguồn»), vì chưa có trang riêng cho từ.
- Nội dung soạn theo tài liệu ghi với `item_field.source = 'document'`: việc soạn chung (`word_enrich`, `grammar_enrich`) không ghi đè nghĩa đó và không gỡ câu ví dụ của tài liệu; bản sếp sửa tay vẫn thắng tất cả. Bài tập soạn theo tài liệu gắn `exercise.document_id` và không bị việc `grammar_exercises` cho nghỉ.
- Trang từ (trong bài học) và trang mẫu hiện «Từ tài liệu: …»; trang mẫu hiện thêm câu ví dụ.

### Đọc hiểu (`content::reading`, `assessment::reading`)

- Hai nguồn, xoay vòng: **từ mục đã học** — gửi 5 mục đang học (ưu tiên mục chưa dùng ở bài nào), AI viết đoạn 150–400 ký tự, cần ít nhất 3 mục đang học mới soạn; app kiểm độ dài và đoạn văn dùng **đủ mọi mục** đã gửi, mỗi mục ít nhất một lần đúng nguyên dạng đã gửi (chữ viết, hoặc cách đọc từ 2 ký tự; động từ, tính từ ở dạng từ điển, không đoán dạng chia); yêu cầu soạn bài dặn AI cùng quy tắc này; **trích tài liệu** — app trích nguyên văn các câu liền nhau của tài liệu (150–400 ký tự, đoạn cuối ≥ 40), AI chỉ ra câu hỏi và bản dịch, trả cả đoạn văn thì bỏ kết quả.
- Luôn giữ sẵn một bài chưa làm (`planner::document::ensure_reading_ready`, gọi khi lưu tài liệu, khi lấy hàng ôn (từ mới vừa vào lịch), khi «Thêm vào lịch ôn» một bài học, khi mở màn và sau khi nộp); chỉ xếp việc, không gọi AI. AI tắt thì việc nằm chờ; bài đã có vẫn làm được.
- 2–3 câu hỏi dạng `choice`, chấm ngay theo đáp án đã lưu; bản gửi giao diện không có đáp án. Mỗi lượt làm ghi `reading_attempt` và `reading_answer` (**chỉ thêm**, trigger chặn sửa và xoá). Đọc hiểu **không tạo thẻ ôn**.
- Hồ sơ `GET /api/profile/skills`: «Đọc hiểu» = số lượt, câu đúng / tổng câu và phần trăm trong 7 và 30 ngày, lần làm gần nhất (`#/profile`).

### API mới

`POST /api/documents` (`{title?, text, source_kind: paste|text, file_name?}`), `POST /api/documents/pdf?name=&title=` (thân là tệp PDF), `GET /api/documents`, `GET /api/documents/{id}`, `POST /api/documents/{id}/accept` (`{candidate_ids}`), `GET /api/reading/next`, `POST /api/reading/{id}/answer` (`{answers: [{question_id, choice, response_ms}], response_ms}`), `GET /api/profile/skills`. `GET /api/grammar/{id}` trả thêm `examples`, `source_documents`, `doc_jobs`; từ trong `GET /api/lessons/{id}` có thêm `documents`.

### Chưa làm ở mốc này

Đọc chữ trong ảnh (OCR), ảnh, đường link web, bộ tách từ hình thái học, ưu tiên mục của tài liệu trong lộ trình (để Mốc 5).

### Chưa kiểm được ở ticket #33

Máy làm ticket không có Rust toolchain: mã Rust và migration `0008` (dựng lại `knowledge_item`) chưa biên dịch, `cargo test` chưa chạy; chỉ `node --test` cho phần giao diện (29 test qua). Chưa đo thời gian nạp lại với `IMPORTER_REVISION` 3; `pdftotext` chưa thử với PDF thật (và chưa có trong ảnh Docker); chất lượng rút từ của AI (G1) chỉ biết khi sếp dùng thử.

## Việc mốc 5 đã quyết (ticket #34)

### Mục tiêu, bài dò, lộ trình (migration `0009`)

- `learner_goal`, `plan_version`, `achievement`, `placement_answer`: chỉ thêm, có trigger chặn sửa và xoá. Đổi mục tiêu hoặc thời gian học chỉ thêm một phiên bản mục tiêu và một `plan_version` kèm lý do; dữ liệu học và thành tựu không bị đụng.
- Lộ trình chỉ «chốt» (bản `plan_version` đầu tiên, `roadmap::finalize`, `POST /api/roadmap/finalize`) sau bước bài dò. Có mục tiêu mà chưa chốt là khảo sát còn dở (`survey_pending`): chưa xếp thẻ mới theo lộ trình, tải lại trang thì quay về khảo sát, không bỏ qua bài dò.
- Bài dò đầu vào (`assessment::placement`, `TARGET_QUESTIONS` = 20) và câu dò «đã biết» (`planner::probe`) dựng từ dữ liệu đã lưu, không gọi AI. Đúng → `known_before`; sai → lỗ hổng, và câu dò sai đưa mục về `learning` kèm lý do trong `plan_pick`; thẻ đã có lịch dài thì đến hạn lại ngay (`memory::lapse_card`, nhật ký cũ giữ nguyên). Câu dò tối đa `PROBES_PER_SESSION` mỗi buổi (lượt «Ôn tập» tải thêm lô thẻ vẫn giữ giới hạn này). Số «vững» dựng từ lịch sử tính cả mốc hạ lịch do câu dò sai. «Đánh dấu cả cấp đã biết» bỏ qua mục đang là lỗ hổng.
- Bộ chấm điểm `planner::score` lưu từng thành phần điểm làm lý do (từ, mẫu và chữ Hán; chữ Hán lấy từ từ có cấp qua `content::kanji_scope`, điểm theo độ thông dụng KANJIDIC2 và từ đang học có chứa chữ); mẫu có mẫu cần biết trước chưa vững bị chặn cứng. Khi chưa có mục tiêu, hành vi cũ giữ nguyên (10 từ N5 mỗi ngày).
- Số thẻ mới mỗi ngày (từ, mẫu, chữ Hán; bỏ từ vựng thì phần của từ chia cho mẫu và chữ Hán) tính từ số phút, thời gian trả lời thật và số thẻ chờ ôn (`planner::roadmap::daily_quota`); «học thêm» thêm `EXTRA_BATCH` thẻ và tính lại ngày dự kiến. Tốc độ đo từ lúc đặt mục tiêu hiện hành (7 ngày đầu sau mỗi lần đổi dùng số theo kế hoạch) chỉ còn để hiển thị và chia nút đường đi. Chặng 14–28 ngày, cột mốc 3–7 ngày.
- Forecast Engine (nhanxet 14/12/2026): ngày dự kiến, chặng, chương và bảng «nếu học N phút» lấy lịch từng mục từ cùng bộ mô phỏng lịch ôn với dự báo tích lũy (`forecast::Basis::plan_run` → `simulate_until_done`, tầm tối đa `MAX_PLAN_DAYS`; `roadmap::Schedule::from_run` đọc dãy `introduced`). Một bộ đầu vào (`Basis`: số phút, suất bền vững `plan_for`, ngày học mỗi tuần thật, tỉ lệ nhớ, giây mỗi lượt, thời gian giới thiệu, thẻ đang có; ngày 0 chỉ học phần suất hôm nay còn trống `first_day`), nên ngày hoàn thành thấy tải ôn và đi cùng con số «sau một năm». Mô phỏng không học hết trong tầm thì không có ngày dự kiến. Ngày bắt đầu của lộ trình lấy qua `profile::goal::first_goal_at`.
- Lộ trình và hôm nay do app tự tính. AI chỉ chạy ở nền: `plan_review` (mỗi tuần đề xuất, sếp duyệt mới áp dụng) và `progress_evidence` (đoạn đọc bằng chứng tiến bộ, dùng lại khuôn và phần kiểm của `reading_passage`). Hai việc này được xếp vào hàng việc nền khi mở luồng học (hôm nay, hàng ôn, buổi 5 phút) và màn lộ trình/tiến bộ, mỗi tuần một lần.

### Động lực (`motivation::{time,progress,rhythm,achievement,evidence}`)

- Thời gian học = tổng `min(response_ms, 60 s)` trên `review_log`, `reading_answer`, câu dò và bài dò đầu vào, nhóm theo ngày địa phương; tổng tích luỹ cộng từ cùng nguồn theo ngày.
- Mức ngày trên lịch và thanh «hôm nay» dùng chung `planner::today` (khối bắt buộc: ôn, lỗ hổng, thẻ mới): thanh đầy 100% đúng khi ngày «đạt mục tiêu». Đạt rồi thì giữ mức đó cả ngày như lịch: phần thêm sau đó (bấm «Học thêm», thẻ vừa đến hạn) là việc không bắt buộc.
- Chuỗi ngày học cho nghỉ 1 ngày mỗi tuần, ngày nghỉ không cộng dồn. Ngày chỉ học 5 phút có giữ chuỗi hay không là hằng `RHYTHM_KEEPS_STREAK` (đang `false`, câu hỏi còn mở trong `plan.md`); lịch ô màu vẫn tô riêng ngày «giữ nhịp».
- Màn Tiến bộ kiểu «hành trình» (Lingora Growth, `motivation::growth`, `GET /api/progress` thêm `skills`, `hero`, `proof`, `first_steps`, `rhythm.heatmap`; `GET /api/progress/day/{ngày}`): không gọi AI. Lịch có bốn mức hoạt động 0–3 theo số câu hoặc số phút (`rhythm::activity_level`) và dấu `rest` riêng cho ngày nghỉ của tuần; độ đều đặn đếm từ ngày học đầu tiên; `sessions` là số buổi hoàn thành, `sessions_started` là số buổi đã mở; `skills` chỉ có số khi đủ `SKILL_MIN_ANSWERS` lượt trong 30 ngày; điểm năng lực (Từ vựng, Kanji, Ngữ pháp, Cách đọc) chỉ tính lượt có chấm đúng sai (`review_log.exercise_type` khác `flip`: chọn đáp án, gõ kana, điền chỗ trống, sắp xếp, ghép cặp), còn thẻ lật tự chấm chỉ tính vào trục Ghi nhớ (`growth::is_checked_exercise`, `tally_skills`; `memory::AnswerRow.exercise_type`); nhật ký hành trình chỉ ghi lần đầu của các phiên bản mục tiêu liên tiếp giống nhau (khảo sát gửi lại). Giao diện: `web/src/growth-view.js` quyết phần nào hiện theo dữ liệu thật (ngưỡng ghi đầu tệp). Màn «Khoa học đằng sau Lingora» (`#/science`, mục «Phương pháp học» trong «Thêm») là dữ liệu tĩnh `web/src/science.js` (phương pháp app đang làm thật, mức bằng chứng thuộc bộ nhãn cố định, trích dẫn đã tra bằng Crossref kèm `verified` và ngày tra; không do AI viết); chip `MethodChip` ở nơi dùng liên kết tới `#/science#<id>`.

### Giao diện

- Lần đầu mở app ở màn chính, khi chưa có mục tiêu (`GET /goal` trả `goal` null) thì `App` chuyển thẳng sang `#/onboarding` bằng `location.replace` (hàm thuần `shouldOpenSurvey` trong `onboarding.js`); mở bằng liên kết sâu (`#/sources`, `#/ai`…) hay `/goal` lỗi thì không chuyển. Khảo sát còn dở thì nút «Làm tiếp khảo sát» nằm trên cùng màn chính.
- Màn `#/onboarding` (khảo sát → bài dò → kết quả và đánh dấu hàng loạt → chờ lập lộ trình; cũng dùng để đổi mục tiêu, bắt buộc ghi lý do), `#/roadmap`, `#/progress`; `Home` dùng `/api/today`. Câu dò xen vào `Quick` và `Review` qua `ProbeBox`.
- Logic thuần có test `node --test`: `daily-goal.js`, `calendar.js`, `probe-session.js`, `onboarding.js`. Tổng kết buổi ôn ghi số phút và «so với hôm qua».
- Furigana câu ví dụ (`sentence-ruby.js`): cách đọc lưu ở thành phần là của dạng từ điển, nên chỉ lấy phần đọc của chữ Hán và đặt trên chữ Hán (変わりました → 変/か), rồi đối chiếu với cách đọc cả câu. Không khớp thì suy từ cách đọc cả câu với phần kana làm mốc; có hơn một cách chia thì không đoán, hiện một dòng kana.

### Chưa kiểm được ở ticket #34

Máy làm ticket không có Rust toolchain: toàn bộ mã Rust và migration `0009` chưa biên dịch, `cargo test` chưa chạy (kể cả `server/tests/{placement,roadmap,probe,motivation}.rs`). Phần giao diện chạy `npm test` (45 test qua) và `npm run build`, nhưng chưa mở trên trình duyệt thật với máy chủ thật. Ngữ pháp và thông tin phần thi JLPT (điểm sàn) viết cứng cần sếp xem lại. Mục «sếp dùng thật 7 ngày» là việc của sếp, chưa tick.

## Lingora Coach (`coach`, `planner::strategy`, `ai::coach_schema`, migration `0011`)

Phần thứ bảy của máy chủ, tách riêng vì Coach cắt ngang `memory` (lịch sử trả lời), `profile` (mục tiêu), `planner` (lộ trình) và `content` (liên kết «dễ nhầm»), rồi lưu nhận định của riêng nó. Coach chỉ đọc các phần kia qua hàm công khai; không sửa dữ liệu học, không tính lịch ôn. Coach xưng «em», gọi người học là «sếp».

### Bảng (chỉ `coach::apply` ghi, trong cùng giao dịch với việc AI; `coach_strategy` do `planner::strategy` ghi)

- `coach_insight`: nhận định (loại `strength/weakness/habit/method/progress`, sự kiện `session/weekly/milestone/goal`), kèm `evidence` (JSON nhãn + con số do code tính) và `seen_at` (rỗng = chưa xem).
- `coach_brief`: thẻ «Hôm nay» (tiêu đề, lời, căn cứ). Từ migration `0013`: `day` (ngày địa phương thẻ dành cho), `layers` (JSON hai lớp AI: `insight`, `strategy`, mỗi lớp có `type`, `text`, `evidence_keys`, `evidence_ids`, `evidence`) và nguồn gốc. Dòng cũ (`layers` rỗng) không làm lời chính nữa, chỉ hiện ở «Nhận xét sau buổi».
- Nguồn gốc (migration `0013`, ở `coach_brief` và `coach_insight`): `job_id`, `context` (ngữ cảnh lúc xếp việc, dạng `ngày|goal:id|logs:n`, xem `coach::Context`), `prompt_version` (`ai::prompt::COACH_*_PROMPT_VERSION`), `model`, `reasoning` (đọc từ `ai_job`), `created_at`. `coach_insight` có thêm `evidence_keys` và `evidence_ids` (id mục học khi căn cứ là mục sai gần đây).
- `coach_report`: tổng kết tuần (một dòng mỗi tuần, khoá theo thứ Hai), gồm `metrics` do code tính và `review_of_previous` (kết luận của code + lời giải thích của AI).
- `coach_proposal`: đề xuất (`mix` hoặc `method`, `level` auto/bounded/approval mặc định `approval`, `duration_days` 7–14 do CSDL chặn, trạng thái `pending/accepted/rejected/expired/evaluated`, `starts_on/ends_on`, `evaluation`).
- `coach_memory`: hồ sơ người học (điểm mạnh, điểm yếu, thói quen, cách đã hiệu quả/không hiệu quả, chiến lược hiện tại); chữ do AI diễn đạt, căn cứ do code viết.
- `coach_strategy`: tỉ lệ thẻ mới đang áp dụng (từ, ngữ pháp, chữ Hán, tổng đúng 100) với ngày bắt đầu/kết thúc. Là cầu nối duy nhất tới lộ trình: `planner::strategy::active_mix(conn, today) -> Result<Option<Mix>>`. Chưa nối vào `compute_quota` (việc của `roadmap`); chưa duyệt hoặc hết hạn thì `None`, lộ trình chạy như cũ.

### Việc AI (hàng đợi `ai_job` có sẵn, khuôn cố định v1 trong `ai/coach_schema.rs`, lời nhắc trong `ai/prompt.rs`)

| Loại | Khoá đầu vào | Xếp khi nào |
| --- | --- | --- |
| `coach_session` | `session:{tổng lượt trả lời}` | Xong buổi 5 phút có ≥ 8 lượt mới kể từ lần Coach xem trước; hoặc ôn ngoài buổi 5 phút đủ ≥ 20 lượt mới. Hai việc cách nhau ≥ 3 giờ; đang có việc chờ/chạy thì không xếp |
| `coach_weekly` | `week:{thứ Hai}` | Lười, khi mở màn/GET của Coach: tuần trọn vẹn vừa qua (Hai–CN) có ≥ 3 ngày học hoặc ≥ 60 lượt. Mỗi tuần một việc |
| `coach_goal` | `goal:{id mục tiêu}` | Ngay sau khi đổi mục tiêu hoặc số phút (không tính mục tiêu đầu tiên) |
| `coach_daily` | `day:{ngày}` | Lần `GET /today` đầu tiên trong ngày (sau khi app đã chọn bài mới), khi sếp đã học ít nhất một ngày trước hôm nay. Không cần ngưỡng 20 lượt: chỉ nói về kế hoạch hôm nay và buổi gần nhất. Kết quả đến sau nửa đêm hoặc sau khi đổi mục tiêu thì bỏ, không ghi |

`coach_session` và `coach_daily` dùng khuôn v2 (thẻ ba lớp); việc v1 còn trong hàng đợi bị từ chối như mọi việc khác phiên bản. Đầu vào kèm `context` và `eligibility` (xem dưới). Kết quả `coach_session` đến muộn: sang ngày khác thì bỏ thẻ «Hôm nay» nhưng giữ nhận định và trí nhớ (chúng nói về buổi đã qua); mục tiêu đã đổi thì bỏ cả thẻ lẫn trí nhớ (việc `coach_goal` sẽ cập nhật). Hai tab mở cùng lúc vẫn chỉ một việc (khoá đầu vào). Lỗi thì thử lại sau `RETRY_DELAY_SECS`, kết quả ghi đúng một lần.

Cùng khoá thì chỉ một việc (dedupe của `ai_job`). Kết quả sai khuôn (thừa/thiếu trường, căn cứ không có trong số liệu đã gửi, nhắc chủ đề chưa đủ dữ liệu, gọi người học là «bạn», đề xuất vượt giới hạn, AI tự đặt kết luận) thì bỏ, ghi lỗi, không lưu gì. `/api/ai/jobs` hiện ba loại này kèm `summary` tiếng Việt (`coach::job_summary`).

### Cổng dữ liệu và ngưỡng (`coach/mod.rs`, một chỗ duy nhất)

- Code tính bằng chứng (`coach::evidence`, không AI), mỗi sự kiện có cỡ mẫu `n` và cờ `enough`. AI chỉ thấy các con số này, không thấy lịch sử thô, và chỉ được nhắc chủ đề đủ dữ liệu.
- Toàn cục: ≥ 20 lượt trong 14 ngày (`MIN_TOTAL_ANSWERS`). Mỗi nhóm (từ vựng, chữ Hán, ngữ pháp, từng kỹ năng): ≥ 20 lượt trong 7 ngày (`MIN_CATEGORY_ANSWERS`), cũng là cỡ mẫu tối thiểu mỗi bên khi so trước/sau. «Đúng» = đánh giá ≥ 3, cùng cách tính với màn Tiến bộ (đã áp «tính là đúng»).
- Mạnh ≥ 85%, yếu ≤ 70% (`STRONG_PERCENT`, `WEAK_PERCENT`). Quên lại nhiều: ≥ 5 thẻ (`MIN_LAPSES`). Sai lặp lại: cùng một mục sai ở ≥ 2 ngày học KHÁC NHAU trong 14 ngày (`REPEAT_WRONG_DAYS`); sai hai lần trong cùng một buổi hay một ngày chưa tính. Quãng nghỉ: ≥ 3 ngày. Chênh tính là «khác» khi ≥ 3 điểm phần trăm. Tổng kết tuần: ≥ 3 ngày học hoặc ≥ 60 lượt.
- Thiếu dữ liệu thì thẻ/báo cáo/hồ sơ trả `needs` (câu tiếng Việt nói còn thiếu gì, ví dụ «Cần thêm khoảng 15 lượt trả lời…»), không bịa. Mọi nhận định lưu kèm căn cứ (`evidence`).

### Ba mức quyền (`coach::Permission`, `permission_of`)

1. `auto`: tự làm (thẻ «Hôm nay», nhận định, trí nhớ, báo cáo, đổi ví dụ/cách giải thích/dạng bài).
2. `bounded`: điều chỉnh trong giới hạn sếp cho phép, có ghi lịch sử. Mức này đã có kiểu và cột nhưng chưa hành động nào dùng vì chưa có giới hạn nào để sếp đặt.
3. `approval`: chờ sếp duyệt. Đổi tỉ lệ kỹ năng và đổi phương pháp luôn ở mức này; mục tiêu, số phút, cấu trúc lộ trình Coach không tự đổi.

### Vòng đời đề xuất

- Tỉ lệ đề xuất (`planner::strategy::Mix::check_proposed`): tổng 100, số nguyên, mỗi phần 10–70, lệch tối đa 20 điểm so với tỉ lệ hiện tại, chỉ đổi phần của loại đủ dữ liệu; thời gian áp dụng 7–14 ngày. Chỉ một đề xuất chờ duyệt hoặc đang áp dụng mỗi lúc.
- `POST /coach/proposals/{id}/accept` đặt `starts_on` = hôm nay, `ends_on` = + số ngày, và với `mix` ghi `coach_strategy`; từ chối thì không đổi gì. Id lạ → 404; đề xuất không còn chờ → 409 `proposal_not_pending`.
- Hết hạn: đề xuất đã duyệt qua `ends_on` thành `expired`; đề xuất chờ duyệt quá 14 ngày cũng `expired` (dọn lười ở các GET của Coach).
- Đánh giá lại: ở tổng kết tuần kế tiếp, **code** so số liệu trước/sau cùng độ dài và đưa kết luận (`worked/mixed/no_effect/too_early`); AI chỉ viết lời giải thích (`review_text`, bắt buộc khi có đề xuất cũ). Đề xuất thành `evaluated`; cách hiệu quả/không hiệu quả đi vào `coach_memory`.

### Thẻ «Hôm nay» và trạng thái

`GET /api/coach/brief` không bao giờ gọi AI.

- Thẻ chia ba lớp, mỗi lớp có nguồn riêng (`layers.{insight,strategy,live}.source`):
  - **Live Facts** (`live`, luôn do code, tính lúc đọc bằng `brief::live_line`): còn bao nhiêu thẻ đến hạn, lỗ hổng, thẻ mới theo loại, đã xong 5 phút chưa. AI không viết con số (kiểm: không có chữ số trừ tên cấp N1–N5), nên một lượt trả lời mới chỉ đổi lớp này.
  - **AI Insights** (`insight`): một nhận định thuộc một loại của `coach::eligibility::InsightType`. Hết hiệu lực theo điều kiện của chính nó: `recent_mistakes` hết khi mọi mục nó nói tới (`evidence_ids`) đã được trả lời đúng lại sau lúc viết (`memory::items_correct_since`); loại khác giữ cả ngày.
  - **AI Strategy** (`strategy`): một chiến lược thuộc `StrategyType` (`consolidate_first`, `review_first`, `review_then_new`, `learn_new`, `light_return`, `observe`, `rest`). Còn hiệu lực khi mục tiêu chưa đổi và `eligibility::strategy_holds` còn đúng với kế hoạch lúc đọc (ví dụ `learn_new` cần còn thẻ mới, `consolidate_first` cần còn lỗ hổng hoặc mục cần củng cố chưa sửa). Tiêu đề AI chỉ dùng khi chiến lược AI còn hiệu lực.
  - Lớp AI hết hiệu lực thì lớp đó về lời do code soạn; `source` của thẻ là `ai` khi còn ít nhất một lớp AI. Thẻ AI chỉ dùng trong đúng `day` của nó (và ≤ 30 giờ). Phần nhận định của thẻ AI ngày trước (tối đa `PREVIOUS_MAX_DAYS` = 3 ngày) trả ở `previous` khi hôm nay chưa có lớp AI nào. Lời do code soạn (`coach::brief::compose`, `source: "rule"`) theo văn mẫu `docs/coach-mau.md`: nối buổi gần nhất (mục cần củng cố, hoặc «hôm qua sếp đã bắt đầu» ở ngày 2), quyết định của hôm nay kèm lý do (còn lỗ hổng → củng cố trước; ≤ `LIGHT_REVIEW` thẻ ôn → dành thời gian cho bài mới; ≥ `HEAVY_REVIEW` → ôn trước), rồi một việc làm ngay. Ngày đầu tiên và quay lại sau quãng nghỉ có lời riêng.
- Nút hành động luôn do code chọn lúc đọc (`action_for`): chưa xong 5 phút → «Bắt đầu học» (Quick); xong rồi mà còn việc → «Tiếp tục học» (Ôn tập); hết việc → «Học thêm».
- Phản hồi thêm `day_number` (ngày thứ mấy từ ngày trả lời đầu tiên), `plan` (`planner::today::plan_counts`: thẻ ôn, lỗ hổng, thẻ mới, số mục mới theo loại; chỉ đọc) và `followup` (mục cần củng cố của ngày học gần nhất trước hôm nay, tối đa 4, từ `assessment::weak`: sai, xem đáp án, đúng nhờ gợi ý; thẻ lật tự chấm «Khó» không tính).
- `state`: `analyzing` (đang có việc; tiêu đề «Em đang chuẩn bị cho hôm nay» khi đó là `coach_daily`), `needs_data`, `ready`, `offline` (AI tắt hoặc chưa nối mà chỉ có thẻ do code soạn), `idle`.
- Phản hồi còn có `learner` (trạng thái người học, xem dưới) và `provenance` (model, mức suy luận, phiên bản lời nhắc, ngữ cảnh của thẻ AI đang dùng; `null` khi toàn lời do code).

### Cổng dữ liệu theo loại (`coach::eligibility`) và trạng thái người học (`coach::state`)

- Trạng thái người học hai chiều, code tính: **vòng đời** (`starting` < 7 ngày, `forming` 7–27, `maintaining` ≥ 28, `returning` khi đang nghỉ ≥ 3 ngày) và **tình trạng học tập** (`overloaded` ≥ `HEAVY_REVIEW` thẻ ôn, `gaps` còn lỗ hổng, `insufficient_data`, `can_speed_up` khi ≥ 60 lượt 7 ngày đúng ≥ 85% sau giai đoạn đầu và lịch ôn nhẹ, `on_track`). Hai chiều độc lập; giao diện hiện nhãn vòng đời ở dòng ngày.
- `Eligibility` gửi kèm việc: loại nhận định được đưa ra kèm đúng các sự kiện làm căn cứ của loại đó (ví dụ `skill_weakness` ← `acc_*` ≤ 70% đủ mẫu; `habit_consistency` ← `study_days` khi đã đủ 7 ngày; `weekly_trend` từ ngày 14; `long_term_ability` từ ngày 30), loại chưa đủ dữ liệu, chiến lược hợp với kế hoạch hôm nay, và id các mục cần củng cố.
- Kiểm kết quả (`coach_schema::check_brief`, `check_insights`): loại phải đủ điều kiện, `evidence_keys` chỉ gồm sự kiện của loại đó; nhận định dạng danh sách cũng theo loại (`weakness` cần `skill_weakness` hoặc `recent_mistakes`…). Danh sách từ khoá chủ đề (`TOPIC_TERMS`) chỉ còn là lớp chặn phụ.
- Chất lượng câu chữ (`coach::quality::lint`, dùng cho lời AI và cho mọi lời code soạn trong test ma trận của `brief.rs`): xưng hô «bạn», khen không căn cứ («tuyệt vời», «cố lên»…), nhận xét giai đoạn trước khi dùng app, câu lặp, câu cụt, quá số câu (mỗi lớp tối đa 2), và chữ số trong lời AI.

### Ngày bắt đầu và độ đều đặn

- `memory::first_answer_at` là ngày bắt đầu dùng app; `Snapshot::with_start` tính `day_number` (ngày bắt đầu là ngày 1).
- Sự kiện `study_days` đếm trên cửa sổ `min(7, day_number)` ngày và chỉ `enough` từ ngày thứ `REGULARITY_MIN_DAYS` (7). Chủ đề `regularity` (từ khoá là các cụm nhận xét nhịp học như «còn thưa», «thưa thớt», «không đều», «chưa đều», «đều đặn hơn»; lời khuyên «ôn lại đều đặn» và lời gọi «thưa sếp» không bị chặn) nằm trong danh sách chưa đủ dữ liệu trước ngày đó: kết quả AI nhắc tới thì bị loại. Mục trí nhớ «học đều đặn» cũng chờ tới ngày đó.
- Sự kiện mới: `day_number`, `last_day` (buổi gần nhất: số lượt, số đúng, mục cần củng cố), `plan_today`.
- Lời chào đầu ngày (`coach_daily`) được nhắc thêm loại mục có trong kế hoạch hôm nay và kỹ năng của mục cần củng cố buổi trước (`trigger::daily_basis`), vì đó là sự kiện cụ thể; nhận định chung về loại hay kỹ năng chưa đủ dữ liệu vẫn bị cấm trong lời nhắc.
- «Hôm qua» (16/12/2026): đầu vào `coach_daily`, `coach_session` kèm `last_day_ago` (ngày học gần nhất cách hôm nay mấy ngày), lời nhắc nói rõ có được dùng «hôm qua» không. Lúc lưu và lúc đọc thẻ, `quality::fix_yesterday` đổi «hôm qua» thành «buổi gần nhất» khi ngày học gần nhất không phải hôm qua.
- Một lần sai chưa phải «chưa nhớ»: ghi chú mục cần củng cố là «Sai 1 lần (nghĩa)», thêm «sau đó trả lời đúng» nếu có (`weak::note_in`); sai từ hai lần mới là «Chưa nhớ…». Lời AI viết «chưa nhớ» khi số liệu chỉ ghi sai một lần thì bị từ chối.
- Lời nhắc `coach_session` và `coach_daily` kèm văn mẫu (`ai/prompt.rs`: `SESSION_EXAMPLES`, `DAILY_EXAMPLES`) và lưu ý chỉ học giọng, không chép số.

### Màn Hôm nay (đợt 1)

- `GET /today` thêm `new_items` (số mục mới theo loại, đã học và còn lại), `studied_minutes`, `goal_minutes`; `minutes_left` chỉ cộng khối bắt buộc (bài đọc không bắt buộc không tính).
- Hai con số thời gian tách nhau: `goal_minutes_left` (còn thiếu bao nhiêu phút để đạt mục tiêu thời gian, ví dụ 5/20 → «còn 15 phút để đạt mục tiêu thời gian») và `minutes_left` (ước tính để xong kế hoạch bắt buộc: «Còn khoảng 6 phút để hoàn thành kế hoạch bắt buộc»).
- Lý do ba tầng: `why_summary` (một câu, luôn thấy), `why` và `picks[].reason` (mở «Vì sao hôm nay học những bài này»), `picks[].score` (`ScoreDetail` của lộ trình, mở «Chi tiết điểm» trong từng bài).
- Đếm thẻ của ngày (`planner::today::DayKinds`, 16/12/2026): thẻ chưa trả lời lần nào của mục đã học từ hôm trước (thẻ nhớ lại) là ôn, nằm trong khối «Ôn thẻ đến hạn», không đếm vào «từ mới»; vẫn bắt buộc để đạt mục tiêu nhưng không đổi luật giữ chuỗi. Mục sếp bấm học trước hôm nay (`roadmap::extra_item_ids`) là bài mới dù bài dò ghi là lỗ hổng.
- Gom thẻ vào đầu ngày (`memory::due_today`, `CardRow::gathered`, 16/12/2026): mọi nơi hỏi «còn thẻ nào phải ôn» (hàng ôn, Quick, Hôm nay, huy hiệu, Coach) lấy cả thẻ hẹn muộn hơn trong hôm nay, để ôn một lần là xong. Bước học trong ngày (5–10 phút) và thẻ chưa nghỉ đủ `GATHER_REST_HOURS` giờ giữ đúng giờ hẹn. Ôn thẻ được gom tính như ôn đúng hạn (`scheduler::schedule`), vì `rs-fsrs` đếm ngày bằng số lần đủ 24 giờ: không bù thì thẻ hẹn 1 ngày ôn sớm một giờ không giãn ra. `due_cards` (so đúng giờ) chỉ còn dùng để tính tải của ngày và trong test.
- Lingora Quick không còn là một dòng trong «Kế hoạch hôm nay» (nó lấy câu từ chính các khối đó); dòng «Học mới» ghi «12 thẻ · 4 từ, 2 chữ Hán và 2 mẫu».
- Thẻ Coach hiện ba lớp thành ba đoạn (nhãn «Lingora Coach soạn» chỉ ở lớp AI, lớp số liệu chữ nhỏ hơn; `heroLayers`), dòng ngày «Thứ…, Ngày N, vòng đời», và thẻ «Nhận xét sau buổi …» từ `previous`. Thẻ Coach gọn hơn và làm hero khi brief có lời ở trạng thái `ready`, `offline` hoặc `analyzing` (`briefHero` trong `web/src/coach-state.js`): ngắt codex-server vẫn thấy lời do code soạn; thiếu dữ liệu hoặc không có lời thì giữ hero Lingora Quick. «Tiếp nối từ hôm qua» khi có mục cần củng cố. Chữ Hán gợi ý và tra chữ chuyển sang «Bài học» (`KanjiExplore.svelte`).

- Trạng thái trực tiếp của kế hoạch (Experience Refinement): `Today.plan_done` đúng khi mọi khối bắt buộc đã xong và hôm nay có lượt trả lời (không có khối bắt buộc thì theo mức “đạt mục tiêu”), kèm `required_done`/`required_total` (`planner::today::required_progress`; bài đọc và phần học thêm không tính). Mức “đạt mục tiêu” của ngày vẫn giữ cả ngày (ticket 45); chỉ trạng thái kế hoạch là trực tiếp. `PlanCounts.new_cards_done` (thẻ mới đã học hôm nay, không tính mục lỗ hổng) cho `coach::eligibility::strategy_holds`.

### Luồng học biết dạy (đợt 2)

- Vòng đời lỗ hổng (`assessment::weak::GapStage`, sửa theo nhận xét vòng 3): `open` (sai) → `exposed` (xem đáp án) → `short_term` (đúng lại nhưng chưa qua khoảng nghỉ, hoặc nhờ gợi ý, hoặc tự chấm “Khó”) → `retained` (tự nhớ, không gợi ý, ở ngày học sau **và** cách lần gặp khó ít nhất `RETENTION_MIN_HOURS` = 8 giờ; 23:59 → 00:01 không tính; 8 giờ là luật kỹ thuật khởi đầu, không phải mốc khoa học về trí nhớ dài hạn) → `applied` (như `retained`, ở câu điền chỗ trống / sắp xếp hoặc kỹ năng dùng trong câu; dùng đúng ngay sau khi được giảng không tính). `resolved()` = từ `retained`. `Gap.evidence` tách loại bằng chứng của lượt đúng cuối: `recognition` (chọn đáp án, ghép cặp) khác `recall` (tự gõ, tự sắp xếp, tự nhớ). Sai hay xem đáp án mới mở lại từ đầu. Tính theo (mục, kỹ năng) từ nhật ký trả lời trong `coach::GAP_LOOKBACK_DAYS` ngày; một mục lấy mức thấp nhất giữa các kỹ năng từng gặp khó. Không có bảng riêng.
- Trạng thái xử lý (`GapStatus`, tính trên toàn bộ lịch sử trả lời của mục (`memory::answers_of_items`), khác giai đoạn): `active` (gặp khó gần đây), `unverified` (quá thời hạn can thiệp mà chưa có bằng chứng: tạm dừng can thiệp, chưa kiểm chứng), `reopened` (đã củng cố rồi lại gặp khó), `consolidated`, `applied`. Lâu không học không biến lỗ hổng thành “đã xong”.
- Nhận định về mục sai (lớp AI của thẻ Hôm nay) hết hiệu lực khi mọi mục đã củng cố (`gap_statuses`), không còn là "trả lời đúng một lần" hay "lâu không gặp".
- Ba chế độ của câu: `QueueCard.mode` là `new` (thẻ chưa ôn của mục chưa từng được trả lời; thẻ kỹ năng vừa mở của mục đã học, như thẻ «nhớ ra từ», là `review` nên không có màn giới thiệu lại), `review` hoặc `intervene`. `intervene` khi mục sai hoặc xem đáp án ở ít nhất `REPEAT_WRONG_DAYS` ngày học khác nhau và lỗ hổng còn mở (`repeat_troubles`); kèm `intervene { days, skill, round, method, note, parts }`. Vòng đời can thiệp (`coach::intervention`): vòng 1 giảng lại cùng cách (`restate`); từ vòng `INTERVENE_SWITCH_ROUND` (giảng lại mà vẫn sai ở ngày học sau) đổi cách (`alternate`: ngữ pháp dùng `explanation_alt`, kanji dùng các từ chứa chữ, từ vựng tách từng chữ Hán qua `parts`). Can thiệp kết thúc khi lỗ hổng tới `retained`, hoặc khi `GAP_LOOKBACK_DAYS` ngày không còn gặp khó; cùng một tiêu chí với vòng kiểm chứng chiến lược về sau. Giao diện báo trước câu và giảng lại sau khi trả lời bằng dữ liệu đã lưu (`web/src/study-extras.js`); không gọi AI.
- `feedback_vi` (không bắt buộc, tối đa `MAX_FEEDBACK_CHARS`, khác `hint_vi`) ở cả bốn dạng bài ngữ pháp, soạn cùng bài; `POST /cards/{id}/answer` trả lại như `hint_vi`. Khuôn `grammar_exercises` giữ v1 vì phiên bản nằm trong khoá chống trùng của `ai_job`: tăng phiên bản sẽ soạn lại mọi bài đã lưu.
- Mặt sau thẻ kanji: `KanjiBrief.words` (tối đa `CARD_WORDS_PER_KANJI`, từ sếp đang học trước) và `kanji_reading` của chữ trong từng từ (`content::kanji_reading`: ghép cách đọc của từ với âm On/Kun theo từng chữ, có biến âm đục, bán đục, âm ngắt っ, 々; mơ hồ thì `None`). Âm biến trong từ (学校: がっ) ghi kèm âm gốc `kanji_reading_base` (ガク) để giao diện hiện “ガク → がっ”, không như một âm mới; cách đọc đặc biệt cả từ (今日, 大人, 明日) không tách được nên chỉ hiện cách đọc cả từ. `han_viet_verified` = âm Hán Việt từ Unihan hoặc sếp sửa; `main_han_viet_first` xếp âm chính (âm hay gặp nhất ở vị trí của chữ trong Hán Việt của các từ chứa nó) lên trước. Âm Hán Việt AI đoán không hiện ở chế độ học (thẻ, Bài học), chỉ hiện ở chế độ sửa.
- Màn kết thúc: `GET /quick/{id}` thêm `weak` (mục cần củng cố của buổi, tối đa `END_WEAK_MAX`) và `goal_reached`; `POST /quick/{id}/finish` thêm cả `coach_queued`. Ôn tập dùng `GET /api/weak?since=<RFC 3339>`. Nhận xét của Coach ở màn kết thúc là nhận định `session` đã lưu, tạo từ lúc buổi bắt đầu (`sessionInsight`); màn hình hỏi lại `GET /coach/insights` vài lần trong lúc việc nền chạy.
- Chế độ tập trung trên điện thoại (`body.focus`, màn Ôn tập và Quick): ẩn cả thanh tab lẫn thanh thương hiệu (`--topbar-h: 0`), `main` chừa `safe-area-inset-top`; sang câu mới thì cuộn về đầu. «Đã biết», «Bỏ…», «Sửa nghĩa» nằm trong menu ba chấm (`ItemMenu.svelte`).

### Daily Classroom (vòng 1)

- Không có bảng hay việc AI mới. `QueueCard.lesson`: bài giảng có cấu trúc đã lưu, chỉ kèm thẻ ngữ pháp `mode = new`. `QueueCard.mode = intervene` chỉ khi kỹ năng của thẻ trùng kỹ năng gặp khó (`assessment::weak::trouble_on`).
- Giao diện (`web/src/lesson-intro.js`, có test): `introBatch` (lô giới thiệu ở đầu hàng đợi), `introOf` (nội dung trang theo loại), `stageLabel`, `knowledgeSummary`, `curriculumOf`. `ReviewSession` giữ `introSeen`, `introList` và sổ `log { learned, fixed }`; `QuickSession` thừa hưởng. Thành phần: `LessonIntro.svelte`, `LearnedSummary.svelte`; màn Hôm nay có hero `lesson` và thẻ “Giáo trình hôm nay”.
- `HeroPeriod.span_days` (màn Tiến bộ) và `coach::weekly::needs_text` khi tuần được tổng kết chưa có buổi nào.

### Daily Classroom (vòng 2, đợt A và B)

- `Summary.due_review` (`planner`): thẻ đến hạn đã học hoặc thuộc lỗ hổng mục tiêu (`profile::goal::gap_ids`), không tính thẻ mới; huy hiệu tab Ôn tập dùng số này, `due_now` giữ nguyên nghĩa cũ. `coach::brief::action_for`: còn thẻ mới (`new_cards_left > 0`) thì nút là “Bắt đầu bài học hôm nay” (`#/review`).
- Tên mẫu ngữ pháp hiển thị: `content::grammar::display_pattern` (máy chủ) và `patternName` trong `web/src/grammar-view.js` thay ghi chú tiếng Anh trong ngoặc của khoá mẫu bằng `label_vi`, không có thì bỏ ngoặc.
- Ngày đang diễn ra không phải ngày bỏ học: `motivation::rhythm::regularity` và `HeroPeriod.span_days` dừng ở hôm qua khi hôm nay chưa có lượt trả lời.
- `KanjiSuggestion.meaning_en`, `item_id`: gợi ý có nghĩa tiếng Việt xếp trước; GET gợi ý xếp hàng soạn nền cho mục chỉ có nghĩa tiếng Anh (`planner::prefetch::enqueue_shown`, như các GET khác).
- Cập nhật sau việc AI (`web/src/ai-watch.js`, có test): hỏi `/api/ai/jobs` (4 giây khi còn việc chờ, 30 giây khi rảnh, và khi quay lại tab), việc mới xong thì phát `lingora:ai-done` với danh sách loại việc; màn đăng ký bằng `onAiDone(kinds, fn)`, tải lại rồi `flashFresh` các phần có `data-ai-fresh` (Coach chỉ loé khi dữ liệu đổi; Ngữ pháp không tải lại khi sếp đang làm bài). Thông báo `doneMessage` theo danh sách `NOTES` có thứ tự (tiêu đề và câu có tên mục từ `subject`), cách nhau `TOAST_GAP_MS`, chỉ ở tab đang hiện, không hiện ở chế độ tập trung; chat với Coach không báo. Các tab dùng chung kết quả hỏi qua `BroadcastChannel('lingora:ai-jobs')`.
- Nhật ký vòng đời bài giảng ngữ pháp (nhanxet 12/12/2026 vòng sau, mục 2; không đổi cách hỏi): máy chủ ghi `tracing` đích `lesson_trace` lúc ghi bài giảng (`job_id`, `item_id`, `revision`) và sau khi commit (`completed_at`); `GET /api/grammar/{id}` trả `lesson.revision` (thời điểm cập nhật của trường bài giảng). Giao diện (`web/src/lesson-trace.js`) ghi theo tab vào `sessionStorage`: sự kiện nhận được, lệnh tải (`request_id`, lý do), phản hồi (`response_revision`, phản hồi cũ bị bỏ khi đã có phản hồi mới hơn), bản đang hiện (`rendered_revision`, đọc từ `data-lesson-revision` trên DOM). Màn quản trị AI có mục “Nhật ký cập nhật bài giảng” báo chỗ phản hồi có bản mới mà màn vẫn hiện bản cũ. Sếp đang ở tab “Soạn sửa” khi bài mới xong thì có lời báo kèm nút “Xem ở tab Học” (bài giảng chỉ hiện ở tab Học). Bài giảng cũ được tự soạn lại tối đa một lần (`ai_job.regenerations = 0`), không soạn lại mãi cho cùng một bản lỗi; trường sếp sửa tay không bao giờ bị soạn lại.
- Quay lại (`web/src/back-nav.js`, có test): `history.scrollRestoration = manual`; mỗi mục lịch sử có id `lgNav`, vị trí cuộn và phần tử vừa bấm lưu ở `sessionStorage` (`lingora:nav`); Back/Forward cuộn về chỗ cũ và gắn `.nav-spot`, đi trang mới thì cuộn về đầu.
- Màn Lộ trình ba tab (`Roadmap.svelte`, tab nhớ ở `sessionStorage` `lingora:roadmap-tab`): Hành trình, Chiến lược, Mô phỏng. `ForecastPanel` nhận `parts` (`metrics`, `load`, `options`, `sim`); `loadVerdict` dựa vào `end_backlog`, `loadNumbers` cho ba số tải học. `RadarPanel hideQuiet` ẩn khi chưa có phát hiện. `PathNodeDetail` hai mức (mặc định gọn, “Khám phá chặng học”).
- Giao diện chung: không gạch chân liên kết, trừ liên kết nằm trong đoạn văn (`:is(p, li, dd, td) > a:not([class])`, gạch mảnh) để không chỉ nhận biết bằng màu; `scrollbar-gutter: stable`; nhãn phím tắt chỉ hiện ở `(hover: hover) and (pointer: fine) and (min-width: 768px)`.

### Thời gian giới thiệu và bài giảng soạn trước (Daily Classroom vòng 2, C1 và C2)

- Bảng `intro_view` (migration `0020`, chỉ thêm; `0021` thêm `quality` và `level`): mỗi lần xem phần giới thiệu một mục mới ghi `item_id`, `kind`, `shown_ms`, cấp JLPT và loại lần xem. Giao diện gửi `POST /api/items/{id}/intro {ms, skipped}` khi bấm tiếp hoặc bỏ qua (`review-session.js` `recordIntro`). Thời gian chỉ tính lúc tab đang hiện (`setHidden` theo `visibilitychange` ở Ôn tập và Quick).
- `memory::classify_intro` xếp mỗi lần xem thành `skip` (bấm bỏ qua), `skim` (dưới `SKIM_SHARE` thời gian dự kiến), `long` (quá `LONG_TIMES` lần, chặn ở mức đó) hoặc `full`. Chỉ lần `full` vào số đo.
- `memory::intro_cost`: thời gian dự kiến là giả định theo loại và cấp (`default_intro_ms`: từ 15 giây, ngữ pháp 60 giây, N3 75 giây, N2/N1 90 giây, kanji 25 giây) nhân hệ số `1 − w + w·r`, với `r` là trung vị tỉ lệ (thời gian thật / giả định) của `INTRO_SAMPLE` lần `full` gần nhất, `w = intro_weight(n)`: 0 khi dưới `INTRO_MIN_SAMPLES` lần, rồi tăng dần tới `INTRO_MAX_WEIGHT`. `intros_between` cho thời gian học trong ngày (`motivation::time::activity_map` cộng vào phút học, không cộng vào lượt trả lời).
- Ngân sách mục mới: `roadmap::budget_cards` chia phần phút còn lại cho (lượt trả lời của một thẻ + `intro_per_card`). `QUOTA_FORMULA` tăng mỗi lần đổi cách đo: suất đã lưu của ngày được tính lại. Bộ mô phỏng (`forecast::SimInput.intro_ms`) tính phần này vào phút làm được; `intro_assumption` ghi đang dùng giả định hay đã trộn bao nhiêu phần số đo thật. Khối “Học mới” trên Hôm nay cộng `intro_left_ms` (theo cấp của từng mục) của mục chưa trả lời.
- Soạn trước bài giảng ngữ pháp (`planner::prefetch::enqueue_lessons`): mẫu sắp học (mục hiển thị ở Hôm nay và `LESSON_LOOKAHEAD` mục kế của bộ xếp) có `explanation_vi`, chưa có bài giảng và chưa có việc, thì xếp việc `grammar_lesson`; tối đa `MAX_OPEN_LESSONS` việc đang mở. Đây là sự kiện “mục sắp học”, không theo lần bấm.
- Mở một mẫu ngữ pháp (`GET /api/grammar/{id}`, `ai::ensure_grammar_content`): bài giảng dùng chung nên đã có bản thì không làm gì; chưa có và chưa từng có việc thì xếp việc soạn ở nền (màn tự cập nhật khi xong); bản AI cũ thiếu nhóm chia bắt buộc thì soạn lại một lần.
- Tầng kiểm kiến thức (`ai::knowledge_check`), ngoài kiểm khuôn: thể cơ bản (て, た, ない, khả năng, bị động) phải có bảng chia đủ theo checklist của chính thể đó (`Form::required`), không đếm số nhóm chung. て/た: う・つ・る, む・ぶ・ぬ, く, ぐ, す, nhóm 2, する, 来る, ngoại lệ 行く. ない: nhóm 1 (u → a), う → わない, ngoại lệ ある → ない, nhóm 2, する, 来る. Khả năng: nhóm 1 (u → e + る), nhóm 2 (+ られる), する → できる, 来る → 来られる. Bị động: nhóm 1 (u → a + れる), う → われる, nhóm 2, する → される, 来る. Mỗi mục ghi quy tắc của đúng thể đó kèm ví dụ; dạng chia do code tính để so. Điều phải nói ngoài bảng (を → が ở thể khả năng, に chỉ người làm ở bị động, ある không có あらない) nằm trong lời nhắc (`Form::teaching_notes`), code không kiểm. Câu hỏi chỉ cho chọn một đáp án thì phải có đúng một đáp án hợp lệ theo yêu cầu của đề; ca code tự nhận ra là chỗ trống chỉ đích đến của động từ di chuyển mà phương án nhiễu có trợ từ còn lại của cặp へ/に. へ và に cùng xuất hiện ở câu khác vẫn được (に chỉ người nhận thì へ sai thật). Lời nhắc của `grammar_lesson` và `grammar_exercises` có luật tương ứng.
- Mẫu điểm Unit trên Lộ trình dùng `content::grammar::display_pattern_of` (`roadmap::path::shown_text`).

### Kế hoạch dạy của Unit (Unit Teaching Plan, migration `0022`)

Thiết kế đã chốt và tiến độ: `docs/unit-teaching-plan.md`.

- Bảng `unit_plan` (module `planner::unit_plan`): mỗi lần AI soạn hay sếp sửa thêm một phiên bản, bản trước thành `superseded`; mỗi `unit_key` (mã mục tiêu và mã tập mục của Unit) chỉ một bản `active`. `origin` là `ai`, `manual` hoặc `mixed`; `edited_fields` là các trường sếp đã sửa, AI soạn lại thì giữ.
- Việc AI `unit_plan` v1 (`ai/unit_plan_schema.rs`, Sol medium theo migration): mục tiêu, điểm giảng, quan hệ phục vụ Unit, anchor, thứ tự giới thiệu trong Unit, bước luyện `guided`/`independent`. Kiểm theo trường; trường sai thì bỏ riêng trường đó (`dropped`) cùng phần phụ thuộc. Quan hệ AI không ghi vào `link`.
- Đầu vào do code dựng: mục của Unit, kiến thức nền (mục ngoài Unit nối bằng quan hệ dùng chung mà sếp đã gặp) kèm trạng thái theo kỹ năng (`skill_state`), quan hệ đã có, mục cần biết trước, cặp sếp đã gạt.
- Sự kiện (`maybe_enqueue`, mỗi lần tối đa một việc, Unit đang học trước rồi Unit kế tiếp): xong `path_units`, xong `unit_plan`, mở Lộ trình, xong buổi học. Xem bằng mắt: `GET /api/ai/unit-plans`.
- Điểm yếu → hoạt động (`unit_plan::weaknesses`, khuôn `WEAKNESS_KINDS`): code tính điểm yếu của mục Unit và mục nền từ dữ liệu học (kỹ năng nghĩa, cách đọc, dùng trong câu đang có lỗ hổng; từ `MIN_SAME_MISTAKES` lỗi đã phân tích cùng nhóm trong `GAP_LOOKBACK_DAYS` ngày; cặp `personal_confusion`), tối đa `MAX_WEAKNESSES`, mục Unit trước. Lời nhắc kèm bảng: quên nghĩa → câu ví dụ có ngữ cảnh; quên cách đọc → bước `kana_input`; nhầm hai mục → điểm giảng đối chiếu hay bước choice/matching có cả hai; nhầm trợ từ → so sánh cấu trúc (điểm giảng có câu, ordering hay choice); sai chia thể → bước `conjugation` hay cloze; biết nghĩa mà chưa dùng được → bước kiểm độc lập. Điểm giảng hay bước luyện chữa điểm yếu ghi `addresses`; code kiểm đúng hoạt động, sai thì bỏ riêng phần `addresses` (bước luyện mục nền thì bỏ cả bước). Không có agent riêng.
- Điểm giảng có `title` tuỳ chọn (4–40 ký tự) làm đầu đề thẻ kết nối.
- Sửa tay (chế độ nâng cao, `UnitPlanEdit.svelte` trong chi tiết Unit): `GET/PUT /api/units/{seq}/plan` đổi mục tiêu, gỡ câu ví dụ, gỡ quan hệ qua `unit_plan::edit` (cùng luật kiểm với bản AI, phiên bản `manual`).

### Kế hoạch dạy trong buổi học (C3 · Kết nối kiến thức, migration `0023`)

- `planner::classroom`, không gọi AI. Lần đầu trong ngày một Unit được dùng (thẻ mới trong hàng đợi, màn Hôm nay) thì chốt bản đang dùng vào `unit_plan_use (local_day, unit_key, plan_id)`; cả ngày dùng bản đó. AI soạn bản mới giữa ngày không đổi bài đang học; ngày sau dùng bản mới. Bản `manual` (sếp tự sửa) dùng ngay.
- Thẻ kết nối (`QueueCard.bridge`, chỉ thẻ `mode = new`): điểm giảng có mục đó và ít nhất một mục khác, ưu tiên điểm có câu ví dụ chứa mục; hiện tối đa `BRIDGE_MAX_ITEMS` mục, mục gần nhất trước (có quan hệ trong kế hoạch, rồi cùng câu), mục đang học cuối, bỏ mục trùng chữ (chữ Hán 本 và từ 本). Giao diện: khối “Kết nối kiến thức” trong `LessonIntro.svelte` (`bridgeOf` ở `lesson-intro.js`); có câu ví dụ thì không hiện thêm câu “Trong câu” của từ.
- Mục tiêu hôm nay (`Today.focus`): điểm giảng có nhiều mục mới của hôm nay nhất, tối đa `FOCUS_MAX`, không lấy mục tiêu của cả Unit. Hiện ở đầu thẻ “Giáo trình hôm nay”.
- Bằng chứng theo phiên bản: lượt trả lời về mục của Unit đã chốt kế hoạch trong ngày ghi `unit_plan_evidence (log_id, plan_id, item_id)` cùng giao dịch với lượt trả lời (bảng riêng, không thêm cột vào `review_log`).

### Luyện có hướng dẫn (C4, migration `0024`)

- `planner::guided`, không gọi AI. Các bước `guided` của bản kế hoạch đã chốt trong ngày được code dựng thành bài thuộc bộ dạng cố định (`build`): khoét mục trong câu ví dụ (chọn đáp án khi đủ `CHOICE_DISTRACTORS` phương án nhiễu cùng loại trong kế hoạch, lọc bằng `knowledge_check::ambiguous_choice`; không đủ thì điền chỗ trống), gõ cách đọc, ghép cặp, chọn nghĩa. Bài qua `exercise::validate_payload`; không dựng được thì bỏ bước.
- Gửi kèm hàng đợi ôn và gói Lingora Quick (`guided`, tối đa `MAX_GUIDED`): bước có mục của Unit đều đang là thẻ mới trong lô hoặc đã học, ít nhất một mục mới trong lô, chưa làm lần nào. `after_intro_of` là các mục mới phải giới thiệu xong trước; giao diện (`review-session.js`, `GuidedPractice.svelte`) chạy bài ngay sau lô giới thiệu, rồi mới vào câu hỏi thường của thẻ (bước tự làm).
- `POST /api/guided/answer {plan_id, step, response_ms, …}`: máy chủ dựng lại đúng bài từ bản kế hoạch rồi chấm (`assessment::grade_exercise`), ghi `guided_practice` (phiên bản, bước, mục, đúng sai, thời gian). Không ghi `review_log`, không đổi lịch FSRS, không ghi câu sai.
- Thời gian: `motivation::time` cộng `guided_practice.response_ms` (chặn `MAX_COUNTED_MS`) vào thời gian học, không tính là lượt trả lời; Hôm nay cộng số bước còn lại × `guided::cost_ms` (giả định `DEFAULT_GUIDED_MS`, từ `GUIDED_MIN_SAMPLES` lần thì trung vị) vào khối “Học mới”.

### Lộ trình có con số (đợt 3)

- Lịch ôn mô phỏng: `memory::SimCard` bọc thẻ FSRS (chỉ `memory/scheduler.rs` chạm rs-fsrs); `memory::scheduled_cards` đọc thẻ đã có lịch. Bộ mô phỏng ở `planner::roadmap::forecast` (module con, dùng được hàm riêng của `roadmap`).
- Tham số lấy từ dữ liệu thật: tỉ lệ nhớ là phần lượt ôn chấm từ “Khó” trở lên trong `RECALL_WINDOW_DAYS` ngày (chưa đủ `MIN_RECALL_ANSWERS` lượt thì dùng mức đích FSRS `DEFAULT_RECALL`, ghi rõ); thời gian một lượt, số ngày học mỗi tuần (28 ngày gần nhất), suất mục mới theo số phút (đúng công thức của lộ trình). Bộ sinh số ngẫu nhiên cố định hạt giống: cùng dữ liệu cho cùng con số.
- Số ngày học mỗi tuần (`forecast::observed_days_per_week`) luôn đo trên cửa sổ 28 ngày: ngày trước lần học đầu tiên tính theo kế hoạch (học mỗi ngày), hôm nay chưa học thì chưa tính là nghỉ. Trước 16/12/2026 cửa sổ chỉ bằng số ngày đã dùng app, nên người mới nghỉ một hôm bị hạ từ 7 xuống 5 ngày mỗi tuần và ngày dự kiến lùi hơn một năm. Nhịp giữ phần lẻ 0,25 ngày (không làm tròn), nên nghỉ thêm một hôm chỉ dời ngày dự kiến một chút; `is_study_day` rải ngày nghỉ trên chu kỳ 28 ngày, ảnh chụp dự báo so được với nhau khi cùng số ngày làm tròn.
- Tách lịch đã biết (`known`: thẻ đang có ngày hẹn) khỏi lịch mô phỏng (ba kịch bản `good`/`normal`/`hard`: tỉ lệ nhớ ±`SCENARIO_UP`/`SCENARIO_DOWN`, cộng mục mới và lượt ôn phát sinh). Ngày nghỉ dồn thẻ sang ngày học kế.
- Nhu cầu tách khỏi khả năng xử lý: mỗi ngày học chỉ làm trong ngân sách phút, thẻ hạn sớm nhất trước; phần không kịp là thẻ tồn (`backlog`), dồn sang ngày học sau, ôn trễ thì xác suất nhớ nhân `SimCard::overdue_factor` (đường cong quên FSRS). Mỗi ngày có `required` (phút cần, kể cả phần tồn), `minutes` (phút làm được), `new_minutes`, `backlog`. Mục mới chỉ lấy phần ngân sách còn lại (`squeezed_days`); ngày phút cần quá ngân sách `OVER_BUDGET_SLACK` tính là vượt. Ngày thiếu giờ thì bớt đều các loại mục mới, phần lẻ cộng dồn sang ngày thiếu giờ sau (trước 16/12/2026 làm tròn xuống nên loại có một mục mỗi ngày mất trắng). Dưới ba con số một năm, giao diện ghi nhịp đã dùng (`yearBasis`) và lý do khi bài hôm nay khác nhịp đó (`today_plan`, `todayDiffers`).
- Nhịp lẻ và tỉ lệ theo cấp (16/12/2026): suất từng loại là số thực (`roadmap::split_rates`; `round_rate` chỉ làm tròn khi hiện: từ 1 trở lên tròn nửa mục, dưới 1 thì «N ngày một mục», N từ 2 tới 7). `deal` giao phần nguyên mỗi ngày, phần lẻ để sang ngày học sau (`DailyQuota.rate`, `carry` trong `plan_day`); bộ mô phỏng dùng cùng hàm. Trước đó mẫu và chữ Hán làm tròn lên mỗi ngày nên lấy chỗ của từ vựng. Tỉ lệ mặc định (`level_mix`) cân theo số mục còn lại ở cấp từ vựng đang học và cấp kế tiếp, một từ hai thẻ, chữ Hán tính nửa phần; loại đã đi trước còn tối thiểu `MIN_KIND_SHARE`, không dừng hẳn. Loại học hết phạm vi thì thẻ của nó chia lại cho loại còn mục (`SimInput.reshare`; tắt khi sếp tự đặt số từ). Tỉ lệ Coach đề xuất và sếp duyệt vẫn được ưu tiên. Không tăng `QUOTA_FORMULA`: suất đã giao của ngày đổi luật giữ nguyên, ngày sau mới theo luật mới. Cơ cấu thời gian tách phút đọc khỏi phút ôn (`PaceOption.reading_minutes`).
- Độ tin cậy của dự báo (`forecast::confidence`, phân loại, không phải thang thống kê): `initial` (dữ liệu ban đầu) cho tới khi có tỉ lệ nhớ đo được, `CONFIDENCE_MIN_STUDY_DAYS` ngày học và `CONFIDENCE_MIN_SPACED` lượt ôn sau khoảng nghỉ từ `CONFIDENCE_SPACED_GAP_DAYS` ngày (`memory::spaced_review_count`), khi đó là `personal`. Mức `calibrated` (đối chiếu dự báo cũ với kết quả thật) chưa có.
- Tích lũy 30/90/180/365 ngày theo loại, chặn ở lượng còn thiếu trong phạm vi; Số mục là lượng tiếp cận, không phải lượng đã thuộc.
- Mô phỏng theo phút (17/12/2026, thay «thêm 1 từ mỗi ngày»): `Simulation.more_minutes` so nhịp đang thử với +5, +10, +15 phút (`EXTRA_MINUTES`): mục tiếp cận thêm sau một năm, giờ học thêm, học hết phạm vi sớm hơn mấy ngày; rỗng khi sếp tự đặt số từ. `Simulation.exam` tính ngược từ ngày thi: từng loại học được tới đâu tới hôm thi, số phút nhỏ nhất (bước `GOAL_STEP`) để học hết trước ngày thi `SOLID_LAG_DAYS` ngày; nếu chỉ vướng chữ Hán (chặn `NEW_KANJI_PER_DAY` chữ mỗi ngày) thì nói riêng số phút cho từ và ngữ pháp. `line` là kết luận do code soạn.
- Dự báo ít nhạy hơn (17/12/2026, `FORECAST_VERSION = 5`, `QUOTA_FORMULA = 5`): mọi số đo (tỉ lệ nhớ, thời gian mỗi lượt lấy trung vị `PLAN_RESPONSE_SAMPLE` lượt, thời gian giới thiệu, ngày học mỗi tuần) chốt ở hết hôm qua, nên học trong ngày không làm ngày dự kiến nhảy; nhịp dùng để tính giữ nguyên phần lẻ, `round_rate` chỉ để hiện chữ; mỗi thẻ có dãy số ngẫu nhiên riêng (`Rng::of`), thêm một thẻ không đổi kết quả của các thẻ khác; thẻ quá hạn tính từ đầu ngày.
- Ba phương án nhịp (`pace_options`): nhịp hiện tại và hai mức phút cao hơn; mỗi phương án có tích lũy một năm, phút cần ở tháng 3 và tháng 12, ngày nhiều nhất, số ngày vượt ngân sách, cơ cấu thời gian tháng đầu (phút ôn, phút học mới) và thẻ tồn nhiều nhất. Không có phương án giảm phút: giảm tải là đổi cơ cấu (thẻ ôn trước, bộ xếp tự bớt mục mới), giảm phút lúc thẻ tồn còn làm thẻ tồn nhiều thêm; thiếu thời gian thật thì sếp đổi số phút ở mục tiêu.
- Bốn chỉ số tách nhau (`metrics`): độ phủ (đã tiếp cận trong phạm vi), ghi nhớ (xác suất nhớ trung bình FSRS của thẻ đang ôn), vận dụng (mẫu ngữ pháp có lượt đúng ở câu điền / sắp xếp, không gợi ý), sẵn sàng thi (luôn “Chưa đánh giá”: app chưa có bài theo dạng đề JLPT và không có phần nghe). Không gọi ngày học hết là “đạt N…”.
- Tín hiệu nhịp (`coach::pace::signal`, ngưỡng một chỗ): `ease_recall` khi tỉ lệ nhớ < `LOWER_BELOW_RECALL` (giữ phút, bớt mục mới, xem lại cách học); `ease_backlog` khi ≥ `LOWER_OVER_DAYS` ngày cần quá ngân sách hoặc còn ≥ `LOWER_END_BACKLOG` thẻ tồn cuối 30 ngày (giữ phút, thẻ ôn trước); `increase` khi tỉ lệ nhớ ≥ `RAISE_MIN_RECALL`, tải trung bình ≤ `RAISE_MAX_LOAD` ngân sách và học ≥ `RAISE_MIN_DAYS_PER_WEEK` ngày; còn lại `keep`. Kiểm lời khuyên: chỉ chặn khuyên tăng thời gian khi tín hiệu không phải `increase`; giữ nhịp, bớt mục mới hay đổi cách học thì Coach được khuyên, và được phân tích mọi phương án sếp hỏi.
- Việc AI `coach_pace` (v2, `ai/coach_schema.rs`): mỗi tuần một lần cho mỗi mục tiêu (khoá `pace:{goal}:{thứ Hai}`), chỉ khi tỉ lệ nhớ đo được từ dữ liệu thật. Con số có nguồn (Grounded Numbers): AI nhận bảng `facts` (mã → con số đã định dạng) và chỉ viết mã `{key}`; code điền số (`fill_facts`), từ chối chữ số AI tự viết, mã lạ, lời hứa thi đỗ, phương án vượt ngân sách và khuyên tăng khi tín hiệu không cho tăng. Không có kết quả AI thì `rule_advice` soạn lời bằng cùng bảng số. Kết quả đọc lại bằng `ai::latest_done`, không thêm bảng; chỉ dùng khi bộ phương án (mã và số phút) vẫn như lúc AI so sánh, khác thì dùng lời của code. Lời AI chỉ hiện khi còn khớp số hôm nay (`coach::pace::still_fits`: cùng mục tiêu, cùng tín hiệu, cùng kết luận kịp hay không kịp kỳ thi (`exam_fit`), cùng bộ mã, mỗi số lệch không quá `FIT_TOLERANCE` hoặc 1); không khớp thì hiện `rule_advice` và lời AI nằm ở `Advice.previous` (giao diện: “Lịch sử chiến lược”). Trước khi kiểm, `ground_numbers` đổi các số trùng đúng một giá trị trong `facts` thành `{key}`, chỉ khi cả số và đơn vị đều khớp (số trơn không có đơn vị thì không đổi) (bỏ đơn vị lặp như “phút phút”); số lạ còn lại bị báo đích danh trong lỗi để lần sửa biết chỗ. Trong lời chung, số trùng giá trị ở nhiều mã được hiểu theo nhịp hiện tại; mã đã có sẵn đơn vị thì không được viết thêm đơn vị sau mã, mã gộp nhiều số chỉ dùng một lần mỗi đoạn. Việc đã hỏng hẳn chỉ xếp lại khi số liệu khác nhiều, và xếp với số liệu mới.
- Chọn phương án là bước sếp duyệt: `POST /api/roadmap/pace {minutes}` đổi số phút của mục tiêu hiện tại qua `roadmap::change_goal` (có bản lộ trình mới, có lý do) rồi `on_goal_changed`.
- Giao diện: `ForecastPanel.svelte` (bốn chỉ số, biểu đồ `LoadChart.svelte` có bảng số, ba phương án kèm lời Coach, mô phỏng tích lũy chỉnh tay), phần tính toán hiển thị ở `web/src/forecast-view.js`. Từ vòng tinh chỉnh 12/12/2026: phần `options` nhận `strategy` (thẻ chiến lược với câu khuyên `strategyHeadline`, hai ngày, chọn một phương án để xem chi tiết, so sánh đủ ba phương án gập lại); phần `sim` nhận `etaOptions`, `examDate` (một bộ chọn phút, thanh `kindBars` hiện tại + tăng thêm, khối tới ngày thi `examView`, khối thêm phút `moreRows`, bảng tính gập lại).

- Experience Refinement: `Measure.value` (chữ hiển thị; vận dụng là “a/b mẫu”) và `Measure.early` (ghi chú khi dưới `EARLY_CARDS` thẻ hoặc `EARLY_PATTERNS` mẫu). `Roadmap.confidence` (`forecast::current_confidence`, không chạy mô phỏng) cho thẻ chiến lược ở đầu màn Lộ trình; thẻ và câu kết luận trên biểu đồ tải do `web/src/path-view.js` (`strategyCard`) và `forecast-view.js` (`loadVerdict`) soạn từ số máy chủ.

### Unit do Lingora Coach nhóm (đợt 3b, `planner::units`)

- Code chọn học gì và thứ tự (bộ chấm điểm); Coach chỉ nhóm một cửa sổ vài ngày học tới thành Unit có tên, năng lực đầu ra (`can_do`, bắt đầu bằng “Sếp có thể”) và lý do (`why`), và xếp thứ tự trong Unit. Cửa sổ: mục đứng đầu hàng chờ từng loại, suất mỗi ngày × `UNIT_WINDOW_DAYS`, tối đa `MAX_WINDOW_ITEMS`, trừ mục đã ở Unit trước; kèm cặp “cần biết trước” trong cửa sổ.
- Việc AI `path_units` (v1, `ai/coach_schema.rs`): kiểm mọi mục có mặt đúng một lần (báo mục sót, trùng, mã lạ), cỡ Unit `UNIT_MIN_ITEMS`–`UNIT_MAX_ITEMS`, mục cần biết trước đứng trước, tên không chữ số và không trùng, `can_do` một câu, `why` tối đa hai câu, không hứa thi đỗ. Kết quả lưu ở chính việc AI (đọc bằng `ai::done_results`), không thêm bảng.
- Thứ tự giữa các Unit giữ theo thứ tự học của code (Unit có mục đứng sớm hơn đi trước): Coach không tự đổi thứ tự lớn; đổi phạm vi hay thứ tự lộ trình vẫn chờ sếp duyệt.
- Bộ xếp (`score::Context::candidates`): mục chưa học của các Unit đi trước theo (Unit, thứ tự trong Unit), mục khác theo điểm; lý do lưu kèm “thuộc Unit …” (0 điểm). Cửa sổ là đúng phần đầu hàng chờ nên chỉ đổi chỗ trong đó; mục mới có điểm cao xuất hiện sau (lỗ hổng, tài liệu) chờ hết các Unit đã nhóm (khoảng `UNIT_WINDOW_DAYS` ngày).
- Sự kiện xếp việc: mở màn Lộ trình khi chưa có Unit hoặc mục chưa học trong các Unit còn dưới `UNIT_REFILL_DAYS` ngày học; không xếp khi đang có việc `path_units` chờ, hoặc cửa sổ đã có việc (kể cả việc hỏng). Không có Unit (ngắt codex-server, kết quả sai khuôn) thì đường đi chia chặng bằng code như trước. `Path.units_status` (`units::status`) cho màn Lộ trình biết đang ở đâu: `basic` (chưa có việc), `organizing` (việc đang chờ, chưa lỗi), `ready` (đã có Unit), `failed` (việc đã dừng, hoặc lỗi và đang chờ thử lại; `ai::latest_status`).
- Đường đi: mỗi Unit là một nút (`PathNode.unit`) ở chương của phần lớn mục của nó; phần không thuộc Unit chia nút như cũ. Bốn trạng thái (`UnitStates`, có thể giao nhau): đã học (có lượt trả lời), đang củng cố (đã học mà chưa vững hoặc còn lỗ hổng chưa xong, kể cả “chưa kiểm chứng”), đã vững (`goal::solid_items` và không còn lỗ hổng), đã vận dụng (đúng trong câu điền chỗ trống / sắp xếp / kỹ năng dùng, không gợi ý, sau `RETENTION_MIN_HOURS` kể từ lần học đầu). `phase`: `learning`, `consolidating`, `solid` (từ `UNIT_SOLID_PCT`% mục vững; đây là luật khởi đầu của Lingora để hiển thị, không phải ngưỡng khoa học, và không mở khoá gì: điều kiện tiên quyết vẫn kiểm theo từng mẫu). Học hết mục thì nút “xong” để sếp đi tiếp, nhưng hiện rõ đang củng cố; FSRS vẫn ôn phần chưa vững.

### Chat với Coach (đợt 4, `coach::chat`, `ai::chat_schema`, `ai::chat_prompt`, migration `0014`)

- Ngoại lệ duy nhất của luật “không gọi AI theo lần bấm”: mỗi câu sếp gửi xếp việc `coach_chat_plan`; kết quả hợp lệ thì code chạy công cụ và xếp `coach_chat_answer`. Lời đáp có thể xin thêm công cụ một lần (`more_tools`), tối đa hai vòng.
- Bảng `coach_chat_turn`: câu hỏi, màn, mục đang xem, trạng thái (`pending`, `done`, `failed`), nguồn (`ai`, `code`), chủ đề, ý định, công cụ đã chạy, căn cứ (`facts`), phương án đã nêu (`offers`), lời đáp, model và mức suy luận. Chỉ `coach::chat` ghi.
- Công cụ (`coach/chat/tools.rs`): 18 công cụ chỉ đọc (`get_today_log` là việc đã làm hôm nay, `get_today_plan` là phần còn lại, `get_forecast_history` là lịch sử ngày dự kiến kèm các số đổi cùng lúc), gọi hàm công khai của các module; mỗi lần chạy nằm trong SAVEPOINT rồi `ROLLBACK`, nên công cụ không thể để lại thay đổi (có test đếm số dòng trước và sau). Công cụ hỏng trả một ghi chú thay vì làm hỏng cả câu. Mỗi công cụ trả `facts` (mã, nhãn, giá trị đã định dạng), ghi chú và khối hiển thị.
- Grounded Numbers như các việc Coach khác: AI viết `{mã}`, code điền bằng `fill_facts`; chữ số gõ tay, mã lạ, lời hứa thi đỗ bị từ chối. Độ dài kiểm theo loại lời đáp (`ANSWER_KINDS`). Khối, căn cứ và phương pháp chỉ được chọn trong thứ công cụ đã trả.
- Ghi: nhận định kèm lời đáp lưu vào `coach_insight` với `event = 'chat'` (qua phần kiểm chất lượng chung); đề xuất phương pháp vào `coach_proposal` chờ duyệt; đề xuất nhịp học chỉ là thẻ, sếp bấm mới gọi `POST /api/roadmap/pace`.
- Hàng đợi: việc chat được `claim_next` lấy trước; hỏng thì thử lại ngay tối đa một lần và chỉ khi sai khuôn, sau đó `coach::chat::on_failure` cho code trả lời. Câu chờ quá 8 phút được `settle_stale` chốt bằng lời của code.
- Sau chat, `claim_next` lấy việc của Coach và nội dung của mục đang có thẻ mới (`memory::items_with_new_cards`) trước các việc khác. Hàng đợi rảnh thì `word_gloss::enqueue_basics` dịch sẵn nghĩa ngắn cho từ N5 rồi N4, mỗi lần một lô, để bài dò và bài đầu của người mới không hiện tiếng Anh. Phương án nhiễu tiếng Việt (`content::meaning_distractors_avoiding`, `meaning_pool_has`) lấy cả nghĩa dịch nhanh khi từ chưa có `meanings_vi`.
- Lời do code soạn (`suggestion_answer`): 15 câu gợi ý dựng sẵn (“Hôm nay mình đã học được gì?” đứng đầu ở màn Hôm nay), chọn theo màn (`suggestions_for`), dùng chính các công cụ trên nên số giống hệt lời AI sẽ thấy.
- Model theo loại việc: `ai_setting` có dòng riêng cho từng loại (cột `model` nay dùng cả cho dòng không phải `*`); `settings::choice_for` lấy model của loại việc nếu có. Migration `0014` gieo mặc định (không ghi đè dòng sếp đã đặt).
- Giao diện: `CoachChat.svelte` (tấm trò chuyện, hỏi vòng trạng thái), `ChatBlock.svelte` (bộ khối cố định: `metrics`, `table`, `chart`, `items`, `simulator`; khối lạ không dựng), hàm thuần ở `coach-chat.js`.

### Lingora Science Layer (`server/science/methods.json`, `coach::methods`, `web/src/science.js`)

- Một danh mục phương pháp cho cả hai phía: máy chủ nhúng bằng `include_str!`, giao diện nhập thẳng tệp JSON (bước build giao diện trong `Dockerfile` chép `server/science`). Nguồn và mức bằng chứng chỉ sửa tay sau khi kiểm; AI không ghi vào đây.
- `methodsFor(tình huống)` và `whyHere` quyết định chỉ báo nào hiện ở đâu; `ScienceIndicator.svelte` dựng ba tầng; chế độ hiển thị (`hide`, `minimal`, `detail`) lưu ở `localStorage`.

### API

`GET /api/coach/brief`, `GET /api/coach/insights[?limit]`, `POST /api/coach/insights/seen`, `GET /api/coach/weekly`, `GET /api/coach/proposals`, `POST /api/coach/proposals/{id}/accept|reject`, `GET /api/coach/memory`. Chỉ tổng kết tuần được xếp lười trong GET; mọi việc khác xếp ở sự kiện (trả lời, xong buổi 5 phút, đổi mục tiêu); `coach_pace` xếp lười trong `GET /api/roadmap/forecast`, tối đa một lần mỗi tuần. Lộ trình có con số: `GET /api/roadmap/forecast`, `GET /api/roadmap/simulate?minutes=&words=&days=`, `POST /api/roadmap/pace`. Chat: `GET /api/coach/chat?screen=&item_id=&kanji=&thread=`, `POST /api/coach/chat`, `GET /api/coach/chat/turns/{id}`.

## Thang gợi ý và luyện đan xen cặp dễ nhầm (`planner::hint`, `planner::contrast`, migration `0012`)

Không gọi AI theo lần bấm: gợi ý chỉ lấy từ dữ liệu đã lưu hoặc do code tính; câu đối chiếu do code dựng từ nghĩa tiếng Việt đã lưu.

### Thang gợi ý

- Áp cho câu chọn nghĩa, gõ cách đọc và bốn dạng bài ngữ pháp (thẻ lật tự chấm nên không có). Bước 1 (nếu có): `hint_vi` đã lưu của bài, hoặc âm Hán Việt đã lưu của từ. Bước 2: gợi ý cấu trúc do code tính (gõ kana: số âm và âm đầu; điền chỗ trống: chữ đầu và số chữ của đáp án mẫu; chọn đáp án hoặc chọn nghĩa: loại một phương án sai; sắp xếp câu: đặt sẵn mảnh đầu; ghép cặp: cho sẵn một cặp; câu đối chiếu: loại một phương án sai). Bước 3 là «Xem đáp án».
- `GET /api/cards/{id}/hint?step=1|2[&exercise_id=][&contrast_with=]` trả `{step, kind: stored|structure, text, eliminate?, place?, pair?, has_more}`; 404 khi không có bước đó. Gợi ý chọn cố định theo thẻ và bài (cùng câu cùng gợi ý). Thẻ trong hàng đợi mang `exercise.hint_steps` (số gợi ý có, 0 nếu chỉ có «Xem đáp án»); bài ngữ pháp trong hàng đợi gửi `hint_vi` rỗng, hiện lại trong kết quả trả lời (`hint_vi`).
- Ghi nhận: `POST /cards/{id}/answer` nhận `hints_used` (0–2) và `gave_up`; `review_log.hints_used`, `review_log.gave_up` (migration `0012`, dòng cũ mặc định 0). **Chấm (`assessment::grade_with_hints`)**: xem đáp án → «Quên» (câu bị ghi là sai, câu trả lời ghi «(xem đáp án)», có dòng `mistake` như câu sai thường); sai → «Quên»; đúng sau gợi ý lộ một phần đáp án (`hint::Cue.reveals`: âm đầu và số âm khi gõ kana, chữ đầu khi điền chỗ trống hay chia thể, mảnh đầu khi sắp xếp, cặp ghép sẵn) → «Quên», vì FSRS coi «Khó» là nhớ thành công (FSRS Rating Policy, nhanxet 14/12/2026; `review_log.hint_revealed`, migration `0025`, `AnswerResponse.hint_revealed`); đúng sau gợi ý không lộ đáp án (gợi ý đã lưu, âm Hán Việt, loại một phương án, nửa câu chứa mảnh sai) → «Khó»; đúng không gợi ý → «Được». «Tính là đúng» cho câu đã dùng gợi ý chỉ nâng tới «Khó», gợi ý đã lộ đáp án thì giữ «Quên» (chỉ rút lỗi); xem đáp án không sửa được. Gợi ý trả thêm `reveals`, giao diện gắn nhãn «lộ một phần đáp án».
- Kỹ năng và thẻ: mỗi kỹ năng một thẻ FSRS, nên nhận diện và tự nhớ không chung lịch: «hiểu nghĩa» là chọn nghĩa (nhận diện), «đọc được» là gõ kana (tự nhớ), «nhìn nghĩa nhớ từ» là thẻ lật xen kẽ điền từ vào câu, thẻ kanji là chọn nghĩa của chữ. Cách đọc của chữ Hán trong từ được kiểm ở thẻ «đọc được» của từng từ, không ghép vào thẻ kanji. Câu máy chấm không bao giờ chấm «Dễ»; thời gian trả lời không dùng để tự chấm.

### Luyện đan xen cặp dễ nhầm

- Sai một mẫu ngữ pháp (thẻ «dùng trong câu») mà mẫu «dễ nhầm» (liên kết `confusable`, hai chiều; lấy mẫu có id nhỏ nhất thoả điều kiện) đã được ôn ít nhất một lần, không bị ẩn hay gỡ, và cả hai mẫu có nghĩa tiếng Việt khác nhau đã lưu → `contrast::schedule_after_wrong` xếp một dòng `recheck` có `source = 'drill'` (dùng lại bảng hẹn kiểm tra lại: «đã làm», một lần hẹn mỗi cặp, huỷ khi «tính là đúng»), đến hạn ngay hôm nay. Không xếp khi cặp đã hẹn hoặc đã làm trong ngày, và câu sai ngay trong bước đối chiếu hay câu kiểm tra lại không xếp thêm. Khi AI phân tích xong và kết luận nhầm hai mẫu, lần hẹn `drill` của câu sai đó được đổi thành lần hẹn `analysis` của ngày kế tiếp (kiểm tra lại bằng bài đối chiếu AI đã soạn, như trước); ba lần sai cùng nhóm lỗi vẫn xếp việc `grammar_reexplain`.
- Hàng đợi Ôn tập và gói Lingora Quick: tối đa 2 cặp (`contrast::MAX_PAIRS_PER_SESSION`), thứ tự theo ngày hẹn rồi id, hẹn quá 7 ngày bỏ; mỗi cặp hai thẻ liền nhau ở đầu hàng (mẫu vừa sai trước), kể cả khi lịch FSRS chưa đến hạn (như câu kiểm tra lại). Mỗi thẻ là câu «chọn đáp án» «Mẫu nào có nghĩa «…»?» với phương án gồm cả hai mẫu và tối đa hai mẫu dễ nhầm khác; thứ tự phương án cố định theo cặp.
- Thẻ trong hàng đợi có `contrast_with: {item_id, text}` (giao diện hiện «Phân biệt với 〜で»), `exercise.data.purpose = "contrast"`, `exercise.recheck_id` ở thẻ đầu của cặp. Trả lời gửi `contrast_with` (= `item_id` đó) với `exercise_type = choice`; kết quả có `contrast_note` (ghi chú `contrast_note` đã lưu của hai mẫu, nếu có; không có trong hàng đợi để khỏi lộ đáp án).

## Knowledge-aware Content (`planner::scope`, nhanxet 14/12/2026)

- Câu ví dụ, câu neo của kế hoạch dạy và đề bài ngữ pháp được dùng từ sếp chưa học nhưng có kiểm soát: code tìm «từ hỗ trợ» và chú thích cách đọc, nghĩa lấy từ kho (`content::word_gloss`: nghĩa tiếng Việt đã lưu kèm nguồn, không có thì nghĩa tiếng Anh JMdict ghi `en`). Từ hỗ trợ không thành thẻ ôn, không gọi AI.
- «Đã biết» (`scope::Scope`): mục đã có thẻ ôn hoặc có trạng thái học (kể cả «đã biết từ trước»), trừ mục đã bỏ.
- Câu đã tách thành phần (`tokens` của câu ví dụ): dùng id của thành phần nội dung (`scope::in_tokens`), bắt được cả từ chỉ có kana. Câu chưa tách (câu neo, đề bài): `scope::in_text` đối chiếu chuỗi với từ có chữ Hán trong kho (`content::words_in_text`, cả thân dạng đã chia: 出かけ của 出かけます), chọn đoạn phủ nhiều chữ Hán trước (銀行 thắng 行 của 行く), cùng số chữ Hán thì từ đã biết trước (行きます: thân 行 của 行く đã học thắng danh từ 行き). Từ viết bằng kana (`content::kana_words_in_text`, theo cách đọc: あした của 明日) chỉ khớp khi đứng riêng: katakana trọn cụm; hiragana đứng đầu câu hay sau dấu câu, theo sau là chữ khác loại hay trợ từ; cách đọc trùng nhiều từ chưa học (はし: 橋, 箸) thì bỏ qua. Chữ Hán hay cụm katakana không khớp kho (từ ngoài danh sách JLPT: 母, スーパー) tra JMdict (`dictionary::gloss_by_written`, nguồn `jmdict`, giao diện ghi «ngoài danh sách học»); JMdict cũng không có thì chữ Hán vẫn được báo, không nghĩa. Thành phần hiragana không khớp kho (trợ từ, この) không được báo. Nghĩa chú thích chỉ lấy đoạn trước «;».
- Giới hạn thử nghiệm (không phải ngưỡng khoa học): câu tới `SHORT_SENTENCE` = 20 ký tự tối đa 1 từ hỗ trợ, dài hơn tối đa 2 (`scope::support_limit`). Kế hoạch dạy AI vừa soạn (`unit_plan::check_support` trong `on_job_done`): câu neo vượt giới hạn bị tách khỏi điểm giảng, ghi lý do vào `dropped`; lời nhắc có luật từ hỗ trợ.
- Nơi hiện: `SentenceView.support` (câu ví dụ của từ trong hàng đợi, `scope::annotate_word` đưa câu ít từ lạ lên trước), `BridgeAnchor.support` (thẻ kết nối), `Exercise.support` (đề bài ngữ pháp, `scope::exercise_support`). Giao diện không còn khối «Từ hỗ trợ chưa học» dưới câu: chữ có chú thích được gạch chân chấm ngay trong câu, đề hay mảnh câu (`Gloss`, `GlossText`, `GlossSentence`); rê chuột (máy tính) hoặc nhấn giữ (điện thoại) thì hiện cách đọc, nghĩa và nguồn nghĩa ngay trên chữ; nhấn giữ trên mảnh câu không tính là chạm chọn mảnh.
- Chú thích theo kỹ năng đang kiểm (nhanxet 14/12/2026 vòng sau, mục 1): hỗ trợ kiến thức ngoài mục tiêu, không lộ kiến thức đang kiểm. Bài ngữ pháp kiểm mẫu chứ không kiểm từ, nên từ chưa học trong câu hỏi, phương án, mảnh câu (bài sắp xếp lấy thứ tự đã xáo, danh sách không lộ thứ tự đúng) và vế ghép đều được chú thích; từ đứng một mình làm trọn một phương án hay một vế ghép là thứ đang được kiểm, không chú thích. Thẻ từ: mục của thẻ không bao giờ là từ hỗ trợ (không lộ nghĩa hay cách đọc đang kiểm). Giao diện: `SupportWords.svelte` («Từ hỗ trợ chưa học · không thành thẻ ôn»), từ hỗ trợ trong câu có furigana được gạch chân chấm (`markSupport`).

## Self-correcting Learning System (nhanxet 14/12/2026 vòng sau, migration `0026`)

- Content Quality Gate, tầng ngữ nghĩa bằng code (`ai::knowledge_check::ambiguous_exercise`): bài chỉ nhận một đáp án thì đáp án còn lại phải sai thật. Một luật chung theo nhóm thay được cho nhau, không thêm luật cấm riêng từng câu: は và が (luôn), に và へ (đích đến của động từ di chuyển hay người nhận của động từ gửi, viết; không phải sau từ chỉ thời điểm), から và ので (chỉ ở bài sửa câu). Bài sửa câu sai mà chỗ sai chỉ là đổi trong một nhóm thì câu gốc không thật sự sai; cách sửa là は hay が thì phải nhận cả trợ từ còn lại (trừ khi có ngữ cảnh), cách sửa に hay へ chỉ hướng cũng vậy (ngữ cảnh không đổi được); câu điền へ chỉ hướng phải nhận cả に; trước động từ đi qua một chỗ (飛ぶ, 泳ぐ, 渡る, 散歩する; 歩く, 走る trừ khi chỉ cách đi như 歩いて行く), を chỉ đường đi nên đúng: chọn へ/に mà có を làm nhiễu, câu điền へ/に thiếu を, hay bài sửa を thành へ/に đều bị chặn; đề trả lời câu hỏi «từ để hỏi + が» (だれが, 何が…) thì đáp án không được là は; câu chọn và câu điền は/が cần ngữ cảnh (câu hỏi, hội thoại, câu trích, hay một câu trọn vẹn đứng trước) hoặc ghi cả hai vào `answers`. Chạy khi lưu bài AI soạn (bài luyện, bài đối chiếu, bài từ tài liệu, luyện có hướng dẫn) và khi khởi động (`ai::sweep_exercises`, gọi `knowledge_check::sweep_stored`): bài đã lưu bị gỡ (`retired_at`) kèm dòng `exercise_issue` nguồn `gate`; bài sếp đã thêm đáp án thì không đụng. Lời nhắc soạn bài nêu ba loại câu hỏi (sửa lỗi thật, luyện mẫu mục tiêu, chọn cách diễn đạt có ngữ cảnh) và các cặp thay được cho nhau. Kiểm bằng model thứ hai cho dạng rủi ro cao chưa làm.
- `ai::exercise_gate` (16/12/2026) thêm hai nhóm luật, chạy cùng chỗ (lúc lưu và lúc rà khi khởi động): `flaw` chặn câu không tự nhiên hay có hai đáp án (に sau 毎朝, きのう…; に/から sau giờ giấc không có まで; の方が có は làm phương án nhiễu; 速い và 早い cùng là đáp án; câu thói quen có đáp án quá khứ; は/が/を ngay sau も; ghép cặp với số lần trần; や/と khi liệt kê; AはB＿＿ điền の方が thay vì より; sửa câu chỉ đổi giữa へ/に/から/まで trước động từ di chuyển), `off_target` chặn bài luyện của mẫu trợ từ mà chỗ trống không hỏi đúng trợ từ đó. Trong một bộ bài AI vừa soạn, bài bị chặn thì chỉ bỏ bài đó; không còn đủ số bài hay số dạng mới soạn lại cả bộ. Thiếu `assessment_intent` thì code tự điền theo dạng bài (`schema::fill_intent`), không từ chối cả bộ.
- «Bài này có vấn đề?» (`POST /api/logs/{id}/report` với `{exercise_id, reason}`, `assessment::mistake::report_exercise`): bản cá nhân xác nhận ngay. Bài bị gỡ và ghi `exercise_issue` nguồn `learner`; lượt trả lời bị vô hiệu (`memory::void_answer`, bảng `review_void`): dòng `review_log` gốc giữ để truy vết, mọi phép tính lịch ôn, lỗ hổng, Evidence Engine, thống kê nhớ đọc qua view `review_log_valid`; thời gian và hoạt động (phút đã học, ngày học, thời gian trả lời) vẫn đọc `review_log`. Lịch FSRS của thẻ dựng lại từ ảnh chụp `card_before` của lượt đó rồi chấm lại lần lượt các lượt hợp lệ sau nó (mức đã sửa nếu có) đúng thời điểm trả lời, nên lượt ôn hợp lệ sau bài sai đề vẫn giữ tác dụng. Câu sai của lượt đó rút khỏi hồ sơ lỗi như «tính là đúng». Lượt đã vô hiệu không «tính là đúng» được nữa. Nhận định Coach đã lưu không bị sửa; lần nhận định sau đọc số liệu đã loại lượt đó.
- Bài bị gỡ vì sai đề thì mọi lượt **sai** ở bài đó cũng bị loại (`mistake::void_flawed`, chạy trong `ai::sweep_exercises` lúc khởi động, 16/12/2026), cùng cách với «Bài này có vấn đề?»: lịch dựng lại, câu sai rút khỏi hồ sơ lỗi, nhận định dựa vào nó hết hiệu lực. Lượt đúng giữ nguyên.
- Lời phân tích lỗi (`mistake_analysis` v2): gọi «sếp», nói vì sao dễ lẫn và một điểm để nhớ, không nhắc lại đáp án; lời gọi «bạn», «người học» bị từ chối. Lỗi phân tích bằng khuôn cũ được xếp viết lại một lần (`ai::refresh_mistake_causes`, chỉ thay lời, không đếm thêm lần sai). Hiện ở màn mẫu ngữ pháp và thẻ «Tiếp nối từ» của Hôm nay (`WeakItem.cause`).
- Nhận định Coach đã lưu: «hôm nay», «hôm qua» được đổi thành ngày của buổi học lúc đọc ra (`quality::dated`, ngày lấy từ `context`), vì việc AI có thể chạy xong hôm sau và lời được đọc lại nhiều ngày.
- Việc Coach đã lỗi mà không còn dùng tới (lời của ngày đã qua, mục tiêu cũ, tuần cũ) được đóng lại với `result.skipped` (`ai::close_obsolete`, lúc khởi động và đầu ngày mới; cùng cách với việc soạn thêm bài luyện đã có lần soạn sau chạy xong), không hiện «cần thử lại» nữa. Cổng dữ liệu luôn để lại ít nhất một chiến lược cho AI chọn.
- Phương án hay đáp án tiếng Nhật còn ghi chú trong ngoặc (`に（destination）`, chép từ tên mẫu) bị cổng kiểm chặn; danh sách mẫu cùng cấp gửi AI làm phương án nhiễu chỉ còn phần tiếng Nhật của tên mẫu.
- Mục đích kiểm tra (`exercise::Intent`, trường `assessment_intent` của bài chọn đáp án, điền chỗ trống, sửa câu sai): `grammar_error` (câu gốc phải thật sự sai; chỉ và bắt buộc cho bài sửa câu sai), `target_pattern` (luyện mẫu mục tiêu, đề nói rõ dùng mẫu này), `expression_choice` (chọn cách diễn đạt; cổng kiểm đòi ngữ cảnh). Bài sửa câu sai có thêm `error_reason_vi` (vì sao câu gốc sai), hiện «Chỗ sai: …» sau khi trả lời. Bắt buộc ở bài `grammar_exercises` mới soạn; bài cũ và các việc khác thì tuỳ chọn. Các trường khác của bản đề xuất đã có sẵn: loại bài là `type`, mục đang kiểm là `item_id` của bài, ngữ cảnh nằm trong `stem`, đáp án nhận là `answers`, lý do của cách sửa là `feedback_vi`.
- Nhận định Coach dựa trên lượt bị vô hiệu (migration `0027`): báo bài làm các dòng `coach_insight` viết từ lúc lượt đó trở đi có mục đó trong `evidence_ids` hết hiệu lực (`coach::store::invalidate_insights_about`, ghi `invalidated_at`, `invalidated_reason`; dòng gốc giữ, không còn hiện, không vào ngữ cảnh Coach). Lớp nhận định và chiến lược của thẻ «Hôm nay» kiểm lúc đọc: mục trong căn cứ có lượt trước lúc viết bị vô hiệu sau đó (`memory::voided_after`) thì lớp đó dùng lời do code soạn. Nhận định chỉ dựa trên số tổng (không gắn mục) giữ nguyên: đó là số liệu lúc viết.
- Repair & Regression: mẫu còn dưới `ai::MIN_ACTIVE_PRACTICE` bài thì xếp lại `grammar_exercises` (một việc cho một sự kiện), đầu vào có `avoid` (tối đa 5 bài đã gỡ kèm lý do) để lời nhắc dặn không soạn lại; bài soạn lại trùng đề bài đã gỡ (`prompt_key`) không được lưu.

## Living Roadmap (`planner::roadmap::living`, migration `0026`)

- `forecast_snapshot`: mỗi ngày một dòng `daily` (ghi đè trong ngày), thêm dòng `change` khi giả định chính đổi (mục tiêu, số phút, số ngày học mỗi tuần, `FORECAST_VERSION`). Trường: ngày dự kiến, phạm vi còn lại, thẻ ôn tồn, mức tin cậy, tỉ lệ nhớ, thời gian mỗi lượt, mục mới hôm nay, mục ngoài kế hoạch hôm nay (`new_items_today` trừ suất kế hoạch), `input_hash` (FNV của phiên bản, mục tiêu, phút, ngày học, tỉ lệ nhớ, thời gian mỗi lượt làm tròn 0,5 giây).
- Ghi khi mở Lộ trình (dùng kết quả vừa tính) và khi mở Hôm nay (`living::refresh`, chỉ mô phỏng lại khi có lượt trả lời hay lượt vô hiệu mới từ lần chụp trước).
- `living::change`: so ảnh chụp hôm nay với ảnh chụp `daily` gần nhất trước hôm nay cùng giả định chính (không có dòng `change` ở giữa); đổi từ `MIN_SHIFT_DAYS` = 2 ngày mới báo. Câu không quy nguyên nhân: nêu ngày cũ và mới, số kiến thức ngoài kế hoạch hôm nay (nếu có), thẻ ôn tồn tăng (khi muộn hơn), «tốc độ trả lời và tỉ lệ nhớ vừa được hiệu chỉnh» khi `input_hash` khác, mục tiêu phút giữ nguyên, kèm «Đây là thay đổi dự báo, không phải cam kết». Hiện: một câu ở Hôm nay (`ForecastChange.svelte` dạng gọn), thẻ đầy đủ ở Lộ trình. Biểu đồ lịch sử dự báo chưa làm.
- Lịch sử dự báo (`living::history`, `GET /api/roadmap/forecast-history`): tối đa `HISTORY_DAYS` = 30 ngày, chỉ chuỗi ảnh chụp `daily` liền nhau cùng giả định chính với ảnh chụp mới nhất (không có dòng `change` ở giữa); mỗi điểm là số ngày dự kiến sớm hơn điểm đầu. Màn Tiến bộ vẽ trong khung đóng sẵn «Hành trình đến mục tiêu» (`ForecastHistory`), không đặt ở Hôm nay, kèm câu «Học đều, vừa sức quan trọng hơn rút ngắn ngày hoàn thành».

## Phương án nhiễu của luyện có hướng dẫn (nhanxet 14/12/2026, mục 7)

- Cùng loại mục và cùng loại từ (động từ với động từ), dạng hợp vị trí trống (`ups::parallel_form`), phương án cũng đúng trong câu bị loại (`knowledge_check::ambiguous_choice`). Thứ tự ưu tiên: mục sếp từng nhầm thật (liên kết `personal_confusion`, đã học, `Label.confused_with`), mục của bước, mục dễ nhầm theo kho (`confusable`), chung chữ Hán, rồi cùng loại. Không gọi AI.

## Tiến bộ: tổng kết ngày và bằng chứng tự chấm (nhanxet 14/12/2026, mục 4 và 6)

- Kỳ «Hôm nay» lấy thành quả học làm trọng tâm: ba ô là mục đã tiếp cận (`HeroPeriod.started`), số ổn định là dòng phụ, kèm câu «Đang xây dựng trí nhớ dài hạn» và chữ Hán học lần đầu trong kỳ (`started_kanji`, tối đa `STARTED_KANJI_MAX`). Kỳ 7 và 30 ngày vẫn lấy kiến thức ổn định làm chính.
- Ba trục loại mục của bản đồ năng lực có `self_rated`: lượt thẻ lật tự chấm trong 30 ngày, hiện riêng («N lượt tự đánh giá, không tính vào điểm») cạnh «a/20 câu kiểm chứng»; lượt cũ không chuyển thành câu khách quan.
