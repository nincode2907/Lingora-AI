# Lingora AI

**Lingora — AI Language Learning.** *Small steps. Smarter learning.*

Web app chạy Docker để học từ vựng, kanji và ngữ pháp tiếng Nhật: ôn ngắt quãng (FSRS), AI soạn bài và sinh bài tập qua codex-server. Một người dùng, chạy local, dùng được trên điện thoại như PWA.

Trạng thái: mới dựng nền, chưa có mã nguồn. Xem `docs/plan.md` để biết các mốc.

## Tài liệu

- `docs/idea.md`: ý tưởng và công nghệ đã chốt.
- `docs/features.md`: chức năng đợt đầu, đợt sau, không làm.
- `docs/plan.md`: các mốc và tiêu chí xong.
- `docs/architecture.md`: bố cục thư mục, 6 phần của máy chủ, quy ước dữ liệu và AI.
- `AGENTS.md`: luật làm việc cho AI trong repo này, gồm bảng tên thương hiệu.
- `assets/brand/`: logo, favicon, icon PWA và `brand.json` (tên, slogan, màu).

## Chạy local

Chưa chạy được: `compose.yaml` cần `Dockerfile`, sẽ có ở mốc 1. Khi có:

```sh
cp .env.example .env
docker compose up --build
```

- Địa chỉ trực tiếp: <http://127.0.0.1:16200>
- Tên miền `language-learn.localhost` qua proxy local: chưa cấu hình, chưa kiểm tra.
- Dữ liệu (SQLite, bộ dữ liệu gốc) nằm trong `./data`, gắn vào container ở `/data`.

## Cổng

Khối cổng do Dev Hub cấp: 16200–16299. Web dùng 16200 (`APP_PORT`), chỉ mở trên `127.0.0.1`. Bảng đầy đủ ở `docs/architecture.md`.

## Điện thoại qua Tailscale

Điện thoại vào app bằng Tailscale Serve (HTTPS trong mạng Tailscale, không mở ra internet). Hướng dẫn từng bước sẽ viết ở mốc 1, sau khi app chạy được.

## Biến môi trường

Xem `.env.example`. `CODEX_SERVER_URL` để trống cho tới mốc 2.
