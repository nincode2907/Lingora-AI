-- 0014: Chat với Coach (đợt 4) và model riêng theo loại việc AI.
-- Chỉ thêm bảng và thêm dòng cài đặt; không sửa hay xoá dữ liệu có sẵn.

-- Một lượt hỏi đáp. Mỗi câu sếp gửi là một dòng; lời đáp ghi vào chính dòng đó khi xong.
--   thread_id      cuộc trò chuyện (các lượt nối tiếp nhau; câu hỏi tiếp theo đọc lại các lượt trước)
--   screen, item_id  ngữ cảnh màn lúc hỏi (màn đang mở, mục đang xem)
--   suggestion     mã câu gợi ý dựng sẵn (code trả lời được khi không có AI), NULL nếu sếp tự gõ
--   status         pending (đang chờ AI) | done | failed
--   source         ai | code (lời do app soạn bằng số thật)
--   topic, intent  mục đích cuộc trò chuyện và điều Coach hiểu về câu hỏi (sau khi giải các từ như
--                  “phương án đó” bằng các lượt trước)
--   tools          JSON các công cụ đã chạy: [{name, args, round}]
--   facts          JSON bảng số liệu công cụ trả về: [{key, label, value}] (căn cứ của lời đáp)
--   offers         JSON các phương án code đã tính mà lượt sau có thể nhắc lại: [{id, label, ...}]
--   answer         JSON lời đáp đã kiểm: {kind, text, blocks, evidence, methods, next, proposal}
CREATE TABLE coach_chat_turn (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id      INTEGER NOT NULL,
    question       TEXT NOT NULL,
    screen         TEXT,
    item_id        INTEGER,
    suggestion     TEXT,
    status         TEXT NOT NULL CHECK (status IN ('pending', 'done', 'failed')),
    source         TEXT CHECK (source IN ('ai', 'code')),
    topic          TEXT,
    intent         TEXT,
    tools          TEXT,
    facts          TEXT,
    offers         TEXT,
    answer         TEXT,
    error          TEXT,
    model          TEXT,
    reasoning      TEXT,
    prompt_version INTEGER,
    created_at     TEXT NOT NULL,
    answered_at    TEXT
);
CREATE INDEX coach_chat_turn_thread ON coach_chat_turn (thread_id, id);

-- Model riêng theo loại việc: cột `model` của dòng không phải `*` trước đây luôn NULL (model theo mức
-- chung), nay được dùng khi có giá trị. Mặc định theo nhận xét ngày 11/12/2026: lời hằng ngày và sau
-- buổi học dùng model nhẹ; nhóm Unit và tư vấn nhịp cần suy luận hơn; chat dùng model mạnh hơn.
-- Dòng sếp đã tự đặt thì giữ nguyên (OR IGNORE). Sửa được ở màn Coach.
INSERT OR IGNORE INTO ai_setting (kind, model, reasoning, updated_at) VALUES
    ('coach_daily',       'gpt-6-luna', 'low',    strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    ('coach_session',     'gpt-6-luna', 'low',    strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    ('path_units',        'gpt-6-luna', 'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    ('coach_pace',        'gpt-6-luna', 'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    ('coach_chat_plan',   'gpt-6-luna', 'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    ('coach_chat_answer', 'gpt-6-sol',  'medium', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));

-- Nhận định ghi từ chat: thêm giá trị `chat` cho cột `event`. SQLite không sửa được CHECK tại chỗ nên
-- dựng lại bảng, chép nguyên mọi dòng (không bảng nào tham chiếu `coach_insight`).
CREATE TABLE coach_insight_new (
    id             INTEGER PRIMARY KEY,
    kind           TEXT    NOT NULL CHECK (kind IN ('strength', 'weakness', 'habit', 'method', 'progress')),
    text           TEXT    NOT NULL,
    evidence       TEXT    NOT NULL,
    event          TEXT    NOT NULL CHECK (event IN ('session', 'weekly', 'milestone', 'goal', 'chat')),
    job_id         INTEGER,
    seen_at        TEXT,
    created_at     TEXT    NOT NULL,
    evidence_keys  TEXT,
    evidence_ids   TEXT,
    context        TEXT,
    prompt_version INTEGER,
    model          TEXT,
    reasoning      TEXT
);
INSERT INTO coach_insight_new (id, kind, text, evidence, event, job_id, seen_at, created_at,
                               evidence_keys, evidence_ids, context, prompt_version, model, reasoning)
SELECT id, kind, text, evidence, event, job_id, seen_at, created_at,
       evidence_keys, evidence_ids, context, prompt_version, model, reasoning
FROM coach_insight;
DROP TABLE coach_insight;
ALTER TABLE coach_insight_new RENAME TO coach_insight;
CREATE INDEX coach_insight_created ON coach_insight (created_at);
