# Lingora AI

**Lingora — AI Language Learning.** *Small steps. Smarter learning.*

Web app chạy Docker để học từ vựng, kanji và ngữ pháp tiếng Nhật: ôn ngắt quãng (FSRS), AI soạn bài và sinh bài tập qua codex-server. Một người dùng, chạy local, dùng được trên điện thoại như PWA.

Trạng thái: Mốc 1 đã xong (khung app, kho kiến thức có liên kết, ôn từ N5 bằng thẻ lật, màn hình kanji và bản đồ thành phần); đang làm Mốc 2 (AI soạn bài, ba dạng ôn từ, thẻ ôn kanji, buổi học 5 phút). Xem `docs/plan.md` để biết các mốc.

## Tài liệu

- `docs/idea.md`: ý tưởng và công nghệ đã chốt.
- `docs/features.md`: chức năng đợt đầu, đợt sau, không làm.
- `docs/plan.md`: các mốc và tiêu chí xong.
- `docs/architecture.md`: bố cục thư mục, 6 phần của máy chủ, quy ước dữ liệu và AI.
- `AGENTS.md`: luật làm việc cho AI trong repo này, gồm bảng tên thương hiệu.
- `assets/brand/`: logo, favicon, icon PWA và `brand.json` (tên, slogan, màu).

## Chạy bằng Docker

```sh
cp .env.example .env
docker compose up --build
```

- Địa chỉ: <http://127.0.0.1:16200>
- Lần build đầu cần mạng: tải crate Rust, gói npm và dữ liệu gốc (JMdict, KANJIDIC2, KRADFILE, danh sách JLPT, Unihan). Lúc chạy thì không cần mạng.
- Lần chạy đầu, máy chủ tự chạy migration rồi nạp dữ liệu gốc vào SQLite (xem log: số từ, số kanji, độ phủ Unihan). Lần sau chỉ nạp lại khi dữ liệu gốc đổi phiên bản, khi bộ nạp đổi bản (`IMPORTER_REVISION`), hoặc khi kho chưa có từ N5 thông dụng nào; nạp lại không đụng thẻ ôn, nhật ký trả lời, trạng thái mục hay nội dung sửa tay.
- Nạp là «tất cả hoặc không»: một nguồn lỗi hay thiếu thì huỷ cả lần nạp, kho giữ nguyên bản hợp lệ trước đó, app vẫn chạy và lần khởi động sau tự thử nạp lại. Lỗi hiện trong log và ở trang «Nguồn dữ liệu».
- Dữ liệu chạy nằm trong `./data` (gắn vào container ở `/data`): `data/lingora.db` là lịch sử học, đừng xoá.
- Tên miền `language-learn.localhost` qua proxy local: chưa cấu hình, chưa kiểm tra.

Dữ liệu gốc được ghim phiên bản ngay trong `Dockerfile` (ARG), nên hai lần build cho cùng dữ liệu:

| ARG | Giá trị đang ghim | Nguồn |
| --- | --- | --- |
| `JMDICT_SIMPLIFIED_TAG` | `3.6.2+20261201004531` | JMdict (`jmdict-eng`), KANJIDIC2 đủ chữ (`kanjidic2-all`), KRADFILE |
| `JLPT_REPO` / `JLPT_COMMIT` | `stephenmk/yomitan-jlpt-vocab` @ `b062d4e38c4bdd0950ae1d4ec55f04b176182e03` | danh sách từ JLPT N5–N1 |
| `UNIHAN_URL` | `https://www.unicode.org/Public/16.0.0/ucd/Unihan.zip` | âm Hán Việt (`kVietnamese`) |
| `OPENJLPT_COMMIT` | `0d1d3410bec90bd4098a7c72de820543cb4f707c` | mẫu ngữ pháp N5–N1: `data/csv/grammar-n{5..1}.csv` của [evanclan/OpenJLPT](https://github.com/evanclan/OpenJLPT) |
| `OPENJLPT_SHA256_N5` … `N1` | mã sha256 của từng tệp (xem `Dockerfile`) | kiểm đúng bản đã ghim; sai mã thì build dừng |

`scripts/fetch-sources.sh` không nhận tag trống hay tên nhánh. Script tải vào một thư mục tạm cạnh thư mục đích, kiểm từng tệp, ghi tag và commit vào `VERSIONS.txt`, rồi mới thay thư mục đích; mất mạng giữa chừng thì bộ nguồn cũ còn nguyên. Mẫu ngữ pháp: app không tự bịa danh sách hay cấp độ, nên đây là nguồn bắt buộc (thiếu tệp hay sai mã sha256 thì build dừng). `scripts/merge-grammar.sh` gộp 5 tệp theo thứ tự N5 → N1 thành `grammar/grammar.csv` (cột `meaning` đổi thành `meaning_en`, thêm `source=OpenJLPT`, giữ `formation`, `notes`, `example_ja`, `example_en` làm trường gốc cho AI dựa vào khi soạn giải thích tiếng Việt); script chỉ gộp được khi mỗi bản ghi nằm trên một dòng, gặp dấu `"` lẻ thì dừng. Thử bằng `sh scripts/test-merge-grammar.sh` (không cần mạng; `npm test` trong `web/` cũng chạy nó). Chạy không dùng Docker thì đặt tệp đã gộp vào `data/sources/grammar/grammar.csv`. Nội dung `VERSIONS.txt` đổi thì app nạp lại. `VERSIONS.txt` hiện ở trang «Nguồn dữ liệu» cùng báo cáo nạp. Muốn lên bản mới: sửa ARG trong `Dockerfile` rồi `docker compose up --build`.

## Phát triển không dùng Docker

Cần Rust (stable) và Node.js 22.

```sh
# Dữ liệu gốc (một lần; cần curl và unzip)
sh scripts/fetch-sources.sh data/sources

# Máy chủ: http://127.0.0.1:16200 (đọc data/sources, ghi data/lingora.db)
cd server && DATA_DIR=../data cargo run

# Giao diện dev: http://127.0.0.1:16201, gọi API ở cổng 16200
cd web && npm ci && npm run dev
```

## Kiểm tra

```sh
cd server && cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked
cd web && npm ci && npm test && npm run build
docker compose up --build
```

### Gọi thử model thật (`ai_probe`)

Chạy bộ đầu vào mẫu cố định của 13 loại việc AI (`server/tests/fixtures/ai_probe/`) qua codex-server thật, in số mẫu qua kiểm khuôn và thời gian gọi. Không mở CSDL, không đụng dữ liệu học; tốn quota codex-server (khoảng 28 lời gọi mỗi lần).

```sh
cd server && cargo run --bin ai_probe -- --url http://127.0.0.1:15600/chat \
  --host-header codex-server.localhost --reasoning low --out /tmp/probe-low.jsonl
# chỉ vài loại việc, effort cao hơn:
cargo run --bin ai_probe -- --url http://127.0.0.1:15600/chat --host-header codex-server.localhost \
  --reasoning medium --kinds grammar_exercises,reading_passage
```

Không có `cargo` trên máy thì chạy trong `rust:1-bookworm` (mount thư mục `server`), với `--url http://host.docker.internal:15600/chat`. Model và effort của app chỉnh ở màn Lingora Coach (`#/ai`, mở từ «Hồ sơ»).

`server/Cargo.lock` và `web/package-lock.json` được commit; Docker build bằng `cargo build --locked` và `npm ci`. `cargo test` dùng SQLite trong bộ nhớ và dữ liệu mẫu viết tay ở `server/tests/fixtures/` (không cần mạng).

## Cổng

Khối cổng do Dev Hub cấp: 16200–16299. Web dùng 16200 (`APP_PORT`), chỉ mở trên `127.0.0.1`. Máy chủ dev của giao diện dùng 16201. Bảng đầy đủ ở `docs/architecture.md`.

## Điện thoại qua Tailscale Serve

Điện thoại vào app bằng Tailscale Serve: HTTPS trong mạng Tailscale (tailnet), không mở ra internet. Cần máy tính và điện thoại cùng đăng nhập một tailnet, và tailnet đã bật HTTPS (MagicDNS + HTTPS certificates trong trang quản trị Tailscale).

1. Chạy app: `docker compose up -d --build`, mở thử <http://127.0.0.1:16200> trên máy tính.
2. Xem cấu hình Serve đang có, để không ghi đè dịch vụ khác trên cùng máy:

   ```sh
   tailscale serve status
   ```

3. Mở một cổng HTTPS trỏ vào app. Cú pháp dưới là của Tailscale bản mới; cổng HTTPS nào được phép thì kiểm bằng `tailscale serve --help` trên máy của sếp:

   ```sh
   tailscale serve --bg --https=16200 http://127.0.0.1:16200
   ```

4. Trên điện thoại (đã bật Tailscale), mở `https://<tên-máy>.<tên-tailnet>.ts.net:16200`. Tên đầy đủ xem bằng `tailscale status` hoặc trong trang quản trị.
5. Cài như app:
   - Android (Chrome): menu ⋮ → «Thêm vào màn hình chính» / «Cài đặt ứng dụng».
   - iPhone (Safari): nút Chia sẻ → «Thêm vào MH chính».
6. Tắt khi không dùng: `tailscale serve --https=16200 off`.

Chưa kiểm trong lab: bước 3–5 cần máy có Tailscale và điện thoại thật.

## Biến môi trường

Xem `.env.example`. Bên trong container còn có `DATA_DIR`, `SOURCES_DIR`, `WEB_DIR`, `BIND_ADDR` (đặt sẵn trong `Dockerfile`).

`CODEX_SERVER_URL` (mốc 2) là địa chỉ `http://` của codex-server nhìn từ trong container. Để trống thì app vẫn chạy đủ: ôn tập, bài đã soạn, buổi 5 phút; việc AI (soạn nghĩa tiếng Việt, câu ví dụ, kanji, gắn chủ đề) chỉ xếp hàng và chạy khi có địa chỉ. `CODEX_SERVER_HOST_HEADER=codex-server.localhost` cho codex-server nhận lời gọi từ container. Giao thức: mục «Giao thức codex-server» trong `docs/architecture.md`.

Trước khi chạy bản có Mốc 2 lần đầu trên kho thật, nên chép dự phòng `data/lingora.db`: migration `0003` dựng lại bảng `knowledge_item` (giữ nguyên id và dữ liệu, có test nâng cấp từ kho Mốc 1).

## Dữ liệu gốc và ghi công

| Nguồn | Dùng cho | Giấy phép |
| --- | --- | --- |
| JMdict (EDRDG), bản JSON của [jmdict-simplified](https://github.com/scriptin/jmdict-simplified) | Từ, cách đọc, nghĩa tiếng Anh, cờ thông dụng | EDRDG, Creative Commons Attribution-ShareAlike |
| KANJIDIC2 (EDRDG) | Âm On, Kun, nghĩa, số nét, lớp, tần suất | EDRDG, như trên |
| KRADFILE (EDRDG) | Thành phần cấu tạo kanji | EDRDG, như trên |
| Danh sách JLPT của Jonathan Waller, bản có số mục JMdict từ [yomitan-jlpt-vocab](https://github.com/stephenmk/yomitan-jlpt-vocab) | Cấp độ từ | Không chính thức; điều khoản cần kiểm lại |
| [OpenJLPT](https://github.com/evanclan/OpenJLPT) (evanclan), commit ghim trong `Dockerfile` | Danh sách mẫu ngữ pháp theo cấp, nghĩa tiếng Anh, cách ghép, ghi chú, câu ví dụ gốc | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) |
| [Unihan](https://www.unicode.org/charts/unihan.html) (Unicode) | Âm Hán Việt (`kVietnamese`) | Giấy phép Unicode |

Trong app, trang «Nguồn dữ liệu» ghi công các nguồn trên và hiện độ phủ Unihan.
