//! Lời nhắc gửi Lingora Coach (qua codex-server). Mỗi loại việc một lời nhắc, ghi rõ khuôn JSON
//! phải trả; app chỉ gửi và nhận chữ.

use super::schema::{
    KanjiInput, TopicInput, WordInput, MAX_EXAMPLES, MAX_MEANINGS_KANJI, MAX_MEANINGS_WORD,
    MAX_SENTENCE_CHARS,
};
use crate::content::topic::TOPICS;

const RULES: &str = "Chỉ trả về đúng MỘT đối tượng JSON theo khuôn dưới đây, không thêm chữ nào \
khác, không thêm trường nào khác. Viết tiếng Việt có dấu, tự nhiên, ngắn gọn.";

fn json_list(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_string())
}

pub fn word_enrich(input: &WordInput) -> String {
    let kanji_lines: Vec<String> = input
        .kanji
        .iter()
        .map(|k| {
            if k.han_viet.is_empty() {
                format!("- {}: (chưa có âm Hán Việt trong dữ liệu gốc)", k.ch)
            } else {
                format!("- {}: {}", k.ch, k.han_viet.join(", "))
            }
        })
        .collect();
    let level = input
        .jlpt_level
        .map(|l| format!("N{l}"))
        .unwrap_or_else(|| "không rõ".to_string());
    format!(
        "Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n\
         {RULES}\n\n\
         Từ: {written} (đọc: {reading}), cấp JLPT {level}.\n\
         Nghĩa tiếng Anh theo JMdict: {meanings}.\n\
         Âm Hán Việt của từng chữ Hán theo dữ liệu gốc:\n{kanji}\n\n\
         Khuôn JSON:\n\
         {{\n\
           \"meanings_vi\": [\"1 đến {max_m} nghĩa tiếng Việt, nghĩa thường dùng trước\"],\n\
           \"han_viet\": \"âm Hán Việt của cả từ, mỗi chữ Hán một tiếng, viết thường, cách nhau một dấu cách; null nếu từ không có chữ Hán hoặc âm Hán Việt không giúp hiểu từ\",\n\
           \"han_viet_warning\": \"một câu cảnh báo nếu âm Hán Việt dễ làm người Việt hiểu sai nghĩa (ví dụ 勉強 «miễn cưỡng» nhưng nghĩa là học); null nếu không cần\",\n\
           \"examples\": [\n\
             {{\n\
               \"ja\": \"câu ví dụ tiếng Nhật ngắn (tối đa {max_s} ký tự), dùng từ trên, từ vựng dễ ở cấp {level}\",\n\
               \"reading\": \"cách đọc cả câu bằng hiragana\",\n\
               \"vi\": \"bản dịch tiếng Việt\",\n\
               \"tokens\": [{{\"surface\": \"đúng như trong câu\", \"base\": \"dạng từ điển\", \"reading\": \"cách đọc dạng từ điển bằng kana\", \"kind\": \"content hoặc function\"}}]\n\
             }}\n\
           ]\n\
         }}\n\n\
         Yêu cầu:\n\
         - 1 đến {max_e} câu ví dụ.\n\
         - han_viet chỉ dùng âm có trong danh sách của từng chữ ở trên (nếu chữ đó có danh sách).\n\
         - tokens tách câu thành từng thành phần theo thứ tự; ghép mọi \"surface\" lại phải ra đúng nguyên câu \"ja\", kể cả dấu câu.\n\
         - kind = \"content\" cho danh từ, động từ, tính từ, trạng từ, đại từ; \"function\" cho trợ từ, trợ động từ, đuôi です/ます, dấu câu.\n\
         - Phải có một thành phần \"content\" có base đúng bằng \"{written}\" hoặc \"{reading}\" và reading đúng bằng \"{reading}\" (dùng từ với đúng cách đọc và nghĩa này, không dùng từ khác cùng chữ viết).\n",
        written = input.written,
        reading = input.reading,
        meanings = json_list(&input.meanings_en),
        kanji = if kanji_lines.is_empty() {
            "(từ không có chữ Hán)".to_string()
        } else {
            kanji_lines.join("\n")
        },
        max_m = MAX_MEANINGS_WORD,
        max_s = MAX_SENTENCE_CHARS,
        max_e = MAX_EXAMPLES,
    )
}

pub fn kanji_enrich(input: &KanjiInput) -> String {
    let han_viet_rule = if input.han_viet.is_empty() {
        "Dữ liệu gốc CHƯA có âm Hán Việt cho chữ này: điền \"han_viet\" là danh sách 1–3 âm Hán Việt \
         (mỗi âm một tiếng, viết thường) nếu bạn chắc chắn; nếu chữ thực sự không có âm Hán Việt \
         (ví dụ chữ do Nhật tự tạo) thì để [] (danh sách rỗng); nếu không chắc thì để null."
            .to_string()
    } else {
        format!(
            "Dữ liệu gốc đã có âm Hán Việt: {}. Đặt \"han_viet\": null.",
            input.han_viet.join(", ")
        )
    };
    format!(
        "Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n\
         {RULES}\n\n\
         Chữ Hán: {literal}\n\
         Âm On: {on}. Âm Kun: {kun}.\n\
         Nghĩa tiếng Anh theo KANJIDIC2: {meanings}.\n\
         Thành phần cấu tạo: {components}.\n\
         Một số từ có chữ này: {words}.\n\n\
         Khuôn JSON:\n\
         {{\n\
           \"meanings_vi\": [\"1 đến {max_m} nghĩa tiếng Việt ngắn, nghĩa thường gặp trước\"],\n\
           \"han_viet\": [\"âm Hán Việt\"], [] hoặc null,\n\
           \"mnemonic\": \"mẹo nhớ ngắn (tối đa 2 câu) dựa trên các thành phần cấu tạo\"\n\
         }}\n\n\
         Yêu cầu:\n\
         - {han_viet_rule}\n\
         - Mẹo nhớ là cách nhớ do bạn nghĩ ra, không được trình bày như nguồn gốc lịch sử thật của chữ.\n",
        literal = input.literal,
        on = input.on.join("、"),
        kun = input.kun.join("、"),
        meanings = json_list(&input.meanings_en),
        components = if input.components.is_empty() {
            "(chưa có dữ liệu)".to_string()
        } else {
            input.components.join(" + ")
        },
        words = if input.sample_words.is_empty() {
            "(chưa có)".to_string()
        } else {
            input.sample_words.join("、")
        },
        max_m = MAX_MEANINGS_KANJI,
    )
}

pub fn topic_tag(input: &TopicInput) -> String {
    let topics: Vec<String> = TOPICS
        .iter()
        .map(|(slug, name)| format!("- {slug}: {name}"))
        .collect();
    let words: Vec<String> = input
        .words
        .iter()
        .map(|w| {
            format!(
                "- id {}: {} ({}) — {}",
                w.id,
                w.written,
                w.reading,
                w.meanings_en.join("; ")
            )
        })
        .collect();
    format!(
        "Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n\
         {RULES}\n\n\
         Gắn mỗi từ dưới đây vào đúng MỘT chủ đề trong danh sách cố định (dùng mã chủ đề). Từ không \
         hợp chủ đề nào (trợ từ, từ trừu tượng...) thì dùng \"other\".\n\n\
         Chủ đề:\n{topics}\n\n\
         Từ:\n{words}\n\n\
         Khuôn JSON:\n\
         {{\"tags\": [{{\"id\": <id của từ>, \"topic\": \"<mã chủ đề>\"}}]}}\n",
        topics = topics.join("\n"),
        words = words.join("\n"),
    )
}
