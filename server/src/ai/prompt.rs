//! Lời nhắc gửi Lingora Coach (qua codex-server). Mỗi loại việc một lời nhắc, ghi rõ khuôn JSON
//! phải trả; app chỉ gửi và nhận chữ.

use super::schema::{
    ContrastInput, DocExtractInput, DocItemInput, GrammarExercisesInput, GrammarInput, KanjiInput,
    MistakeInput, ReadingInput, ReexplainInput, TopicInput, WordInput, MAX_DOC_EXERCISES,
    MAX_DOC_SENTENCE_CHARS, MAX_DOC_WORDS, MAX_EXAMPLES, MAX_EXPLANATION_CHARS, MAX_MEANINGS_KANJI,
    MAX_MEANINGS_WORD, MAX_SENTENCE_CHARS, MIN_DOC_EXERCISES, MIN_EXERCISE_KINDS,
};
use crate::assessment::CATEGORIES;
use crate::content::exercise::{BLANK, MAX_FEEDBACK_CHARS};
use crate::content::grammar::{Candidate, MAX_PREREQUISITES};
use crate::content::reading::{MAX_PASSAGE_CHARS, MIN_PASSAGE_CHARS};
use crate::content::topic::TOPICS;

/// Cách trích dẫn trong chữ AI viết (ticket #54): người học không muốn thấy dấu ngoặc nhọn kép.
/// Ký tự ghi bằng mã `\u{ab}` `\u{bb}` để mã nguồn không chứa dấu đó trong chuỗi hiển thị.
macro_rules! quote_rule {
    () => {
        "Khi cần trích một từ, một nghĩa hay tên mục, dùng ngoặc kép thường “…”; không dùng dấu \u{ab} \u{bb}."
    };
}

pub(crate) const RULES: &str = concat!(
    "Chỉ trả về đúng MỘT đối tượng JSON theo khuôn dưới đây, không thêm chữ nào \
khác, không thêm trường nào khác. Viết tiếng Việt có dấu, tự nhiên, ngắn gọn. ",
    quote_rule!()
);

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
           \"han_viet_warning\": \"một câu cảnh báo nếu âm Hán Việt dễ làm người Việt hiểu sai nghĩa (ví dụ 勉強 “miễn cưỡng” nhưng nghĩa là học); null nếu không cần\",\n\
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

// ---------------------------------------------------------------------------------------------
// Mốc 3: ngữ pháp

pub(crate) fn level_text(level: Option<i64>) -> String {
    level
        .map(|l| format!("N{l}"))
        .unwrap_or_else(|| "không rõ".to_string())
}

pub(crate) fn candidate_lines(list: &[Candidate]) -> String {
    if list.is_empty() {
        return "(không có)".to_string();
    }
    list.iter()
        .map(|c| {
            format!(
                "- id {}: {} ({}) — {}",
                c.id,
                c.pattern,
                level_text(c.level),
                if c.meaning_en.is_empty() {
                    "(chưa có nghĩa)"
                } else {
                    c.meaning_en.as_str()
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn grammar_enrich(input: &GrammarInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nMẫu ngữ pháp: {} (cấp JLPT {}). Nghĩa tiếng Anh theo dữ liệu gốc: {}.\n\n",
        input.pattern,
        level_text(input.level),
        if input.meaning_en.is_empty() {
            "(chưa có)"
        } else {
            input.meaning_en.as_str()
        }
    ));
    if input.pattern.contains('（') || input.pattern.contains('(') {
        out.push_str("Phần trong （…） hoặc (…) của mẫu là ghi chú phân biệt hoặc phần có thể lược bỏ của dữ liệu gốc, không phải phần cố định của mẫu.\n\n");
    }
    out.push_str(&source_notes(input));
    out.push_str("Các mẫu đã có trong kho mà bạn được chọn làm “cần biết trước” (chỉ chọn id trong danh sách này):\n");
    out.push_str(&candidate_lines(&input.candidates));
    out.push_str(&format!(
        "\n\nKhuôn JSON:\n\
         {{\n\
           \"meanings_vi\": [\"1 đến 4 nghĩa tiếng Việt ngắn của mẫu\"],\n\
           \"explanation_vi\": \"giải thích tiếng Việt: dùng khi nào, ghép với loại từ nào và chia thế nào, sắc thái; tối đa {max} ký tự\",\n\
           \"prerequisite_ids\": [id các mẫu trong danh sách trên mà người học nên biết trước, tối đa {pre}; [] nếu không cần]\n\
         }}\n\n\
         Yêu cầu:\n\
         - Không tự thêm mẫu ngoài danh sách; không chọn chính mẫu này.\n\
         - Giải thích ngắn gọn, có ít nhất một ví dụ tiếng Nhật kèm nghĩa tiếng Việt.\n\
         - Nếu có tư liệu gốc ở trên, dựa vào cách ghép và ghi chú đó, không nói trái với chúng; dịch sang tiếng Việt, không chép nguyên văn tiếng Anh.\n\
         - Gọi loại từ bằng tiếng Việt (danh từ, động từ, tính từ): viết “Danh từ + を”, không viết “Noun + を” hay “N + を”.\n",
        max = MAX_EXPLANATION_CHARS,
        pre = MAX_PREREQUISITES,
    ));
    out
}

/// Cách ghép, ghi chú và ví dụ của dữ liệu gốc (tiếng Anh/Nhật) cho `grammar_enrich`; rỗng nếu nguồn
/// không có gì.
fn source_notes(input: &GrammarInput) -> String {
    let mut lines = Vec::new();
    if !input.formation.is_empty() {
        lines.push(format!("- Cách ghép: {}", input.formation));
    }
    if !input.notes.is_empty() {
        lines.push(format!("- Ghi chú: {}", input.notes));
    }
    if !input.example_ja.is_empty() {
        if input.example_en.is_empty() {
            lines.push(format!("- Ví dụ: {}", input.example_ja));
        } else {
            lines.push(format!(
                "- Ví dụ: {} ({})",
                input.example_ja, input.example_en
            ));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "Tư liệu gốc của mẫu (tiếng Anh/Nhật, từ nguồn OpenJLPT; dùng làm căn cứ, không bịa thêm):\n{}\n\n",
        lines.join("\n")
    )
}

/// Mô tả khuôn bài tập (dùng chung cho bài luyện và bài đối chiếu).
fn exercise_schema_text() -> String {
    let mut t = String::new();
    t.push_str("Mỗi bài là một đối tượng có trường \"type\" và các trường của dạng đó:\n");
    t.push_str("- {\"type\": \"choice\", \"stem\": \"câu hỏi, thường là câu tiếng Nhật có chỗ trống\", \"hint_vi\": \"gợi ý tiếng Việt (bản dịch hoặc tình huống)\", \"correct\": \"đáp án đúng\", \"distractors\": [\"đúng 3 phương án sai, khác nhau, khác đáp án đúng\"]}\n");
    t.push_str(&format!(
        "- {{\"type\": \"cloze\", \"stem\": \"câu tiếng Nhật có ĐÚNG MỘT chỗ trống viết là {BLANK}\", \"hint_vi\": \"bản dịch tiếng Việt của câu\", \"answers\": [\"các đáp án đúng; đáp án đầu là đáp án mẫu; liệt kê mọi đáp án đúng khác (ví dụ cách nói tương đương) nếu có\"], \"readings\": [\"cách đọc của các đáp án chỉ bằng kana, hoặc []\"]}}\n"
    ));
    t.push_str("- {\"type\": \"matching\", \"hint_vi\": \"yêu cầu ghép bằng tiếng Việt\", \"pairs\": [{\"left\": \"...\", \"right\": \"...\"}]}  (3 đến 5 cặp; các vế trái khác nhau, các vế phải khác nhau)\n");
    t.push_str("- {\"type\": \"ordering\", \"hint_vi\": \"bản dịch tiếng Việt của câu\", \"sentence\": \"câu tiếng Nhật đầy đủ\", \"pieces\": [\"3 đến 8 mảnh khác nhau, đúng thứ tự của câu; ghép lại phải ra đúng sentence\"], \"alt_orders\": [[chỉ số mảnh theo một thứ tự đúng khác, nếu câu có cách sắp xếp đúng khác; [] nếu không]]}\n");
    t.push_str("- {\"type\": \"correction\", \"hint_vi\": \"bản dịch tiếng Việt của câu ĐÚNG\", \"pieces\": [\"câu SAI chia 3 đến 8 mảnh theo thứ tự; đúng một mảnh sai\"], \"wrong_index\": chỉ số mảnh sai (từ 0), \"answers\": [\"các cách sửa đúng cho mảnh sai, cách đầu là cách mẫu\"]}  (lỗi phải là lỗi người Việt hay mắc với mẫu này: trợ từ, chia sai, nhầm mẫu gần nghĩa)\n");
    t.push_str("- {\"type\": \"conjugation\", \"hint_vi\": \"câu hoặc tình huống tiếng Việt cần dạng này\", \"base\": \"từ ở dạng gốc, ví dụ 食べる\", \"form_vi\": \"dạng cần chia, ví dụ thể て\", \"answers\": [\"dạng đã chia đúng\"], \"readings\": [\"cách viết kana của đáp án, hoặc []\"]}  (chỉ dùng khi mẫu đòi một dạng chia cụ thể)\n");
    t.push_str("- {\"type\": \"situation\", \"hint_vi\": \"gợi ý về sắc thái\", \"question_vi\": \"câu hỏi tiếng Việt, ví dụ Tình huống nào hợp với に際して?\", \"correct\": \"tình huống hợp, tiếng Việt\", \"distractors\": [\"1 đến 3 tình huống không hợp, tiếng Việt\"]}  (dùng cho mẫu có sắc thái, mức trang trọng hoặc văn cảnh riêng)\n");
    t.push_str(&format!(
        "Mọi dạng có thêm trường \"feedback_vi\": phản hồi tiếng Việt hiện ngay sau khi người học trả lời, \
         1–2 câu, tối đa {MAX_FEEDBACK_CHARS} ký tự: vì sao đáp án đúng trong chính câu này (dấu hiệu nào trong \
         câu chọn ra mẫu), và nếu có phương án dễ nhầm thì vì sao nó sai ở đây. Không chép lại hint_vi, không \
         giảng lại toàn bộ mẫu.\n"
    ));
    t.push_str(
        "Bài choice, cloze và correction có thêm trường \"assessment_intent\" (mục đích kiểm tra), một trong: \
         \"grammar_error\" (sửa lỗi ngữ pháp: câu gốc phải thật sự sai; chỉ dùng và bắt buộc dùng cho correction), \
         \"target_pattern\" (luyện mẫu mục tiêu: có thể có cách nói khác cũng đúng, nhưng đề phải nói rõ là dùng \
         mẫu này), \"expression_choice\" (chọn cách diễn đạt phù hợp: stem phải có ngữ cảnh như câu hỏi, hội \
         thoại hay một câu đứng trước). Bài correction có thêm \"error_reason_vi\": vì sao câu gốc sai (lỗi ngữ \
         pháp nào), tiếng Việt, một câu ngắn.\n",
    );
    t
}

pub fn grammar_exercises(input: &GrammarExercisesInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nMẫu ngữ pháp: {} (cấp JLPT {}). Nghĩa tiếng Anh theo dữ liệu gốc: {}.\nMột vài mẫu cùng cấp (dùng làm phương án nhiễu khi hợp lý): {}.\n\n",
        input.pattern,
        level_text(input.level),
        if input.meaning_en.is_empty() {
            "(chưa có)"
        } else {
            input.meaning_en.as_str()
        },
        if input.similar.is_empty() {
            "(không có)".to_string()
        } else {
            input.similar.join("、")
        }
    ));
    out.push_str("Soạn bài tập luyện đúng mẫu này, từ vựng dễ ở cấp của mẫu.\n\n");
    out.push_str("Khuôn JSON: {\"exercises\": [bài, bài, ...]}\n");
    out.push_str(&exercise_schema_text());
    out.push_str(&format!(
        "\nYêu cầu:\n\
         - 6 đến 8 bài, có ít nhất {MIN_EXERCISE_KINDS} dạng bài khác nhau trong các dạng trên.\n\
         - Chọn dạng theo bản chất của mẫu, mỗi dạng đo một năng lực: choice và situation đo nhận diện, \
         cloze và conjugation đo nhớ lại, ordering và correction đo vận dụng. Không soạn ba câu choice \
         rồi coi là ba dạng.\n\
         - Mọi bài đều có hint_vi và feedback_vi bằng tiếng Việt.\n\
         - Câu điền chỗ trống: liệt kê trong answers mọi đáp án đúng, không chỉ đáp án mẫu.\n\
         - Câu hỏi chỉ cho chọn một đáp án thì phải có đúng một đáp án hợp lệ theo yêu cầu của đề. Nếu câu \
         nhận được hai đáp án, viết lại đề hoặc đổi phương án nhiễu; không cấm hai trợ từ cùng xuất hiện ở \
         câu khác (ví dụ đích đến của 行く nhận cả へ lẫn に nên không để に làm phương án nhiễu cho へ trong \
         câu đó; còn に chỉ người nhận thì へ là phương án nhiễu sai thật). Phân biệt mục đích: luyện dùng mẫu \
         (phương án nhiễu phải sai trong câu này); phân biệt hai mẫu gần nhau (hỏi sắc thái hay tình huống, \
         không bắt chọn một khi cả hai đều đúng); kiểm tra tổng hợp (dùng cloze và liệt kê mọi đáp án đúng).\n\
         - Không dùng chỗ trống {BLANK} ở dạng bài khác ngoài choice và cloze.\n\
         - Phân biệt ba loại câu hỏi: sửa lỗi ngữ pháp (câu gốc phải thật sự sai, không phải câu đúng với \
         sắc thái khác); luyện mẫu mục tiêu (có thể có cách nói khác cũng đúng, nhưng đề phải nói rõ là \
         dùng mẫu này); chọn cách diễn đạt phù hợp (phải cho đủ ngữ cảnh).\n\
         - Các cặp thường thay được cho nhau: は và が, に và へ (đích đến của động từ di chuyển, người nhận \
         của động từ gửi), から và \
         ので. Không soạn bài sửa câu sai mà chỗ sai chỉ là đổi trong một cặp như vậy. Muốn kiểm は hay が \
         thì cho ngữ cảnh bằng câu hỏi hoặc hội thoại (ví dụ: 誰がご飯を食べますか。妹＿＿ご飯を食べます。).\n\
         - Trước động từ đi qua một chỗ (飛ぶ, 泳ぐ, 渡る, 散歩する, đi bộ hay chạy trong một nơi), を chỉ \
         đường đi qua (空を飛ぶ, 橋を渡る) nên cũng đúng: không để を làm phương án nhiễu cho へ hay に ở đó, \
         và câu điền thì ghi cả を.\n\
         - Bài sửa câu hay câu điền mà đáp án là は hoặc が, câu lại không có ngữ cảnh: ghi cả trợ từ còn lại \
         vào answers (ví dụ sửa わたしを thành わたしは thì answers gồm cả わたしが).\n\
         - Từ chỉ thời gian như 朝, 毎朝, 毎日, きのう, 今日, あした, 来週 dùng trực tiếp, không kèm に; に chỉ đi \
         với giờ, thứ, ngày tháng (7時に, 日曜日に).\n\
         - Mẫu là một trợ từ thì chỗ trống ở choice và cloze phải là chính trợ từ đó, không hỏi từ khác \
         trong câu.\n\
         - Sau giờ giấc, に và から thường cùng đúng (9時に／9時から): muốn hỏi から thì câu phải có まで. は cũng \
         đúng ở chỗ của の方が (りんごはバナナより…): không để は làm phương án nhiễu.\n\
         - や và と khi liệt kê thường cùng đúng: không để と làm phương án nhiễu cho や (hoặc thêm など vào \
         câu), không soạn bài sửa câu đổi giữa hai từ này. AはB＿＿… thì điền より, không phải の方が. 一週間に三回 \
         và 一週間で三回 đều đúng. Không soạn bài sửa câu mà câu gốc vẫn đúng với nghĩa khác (学校へ帰る／学校から\
         帰る), hay cách sửa chỉ thay danh từ. に của tần suất đứng sau khoảng thời gian (一日に二回), không đứng \
         sau số lần.\n\
         - Không đặt đáp án ở quá khứ trong câu nói thói quen (毎朝, 毎日, いつも) khi không có mốc quá khứ. \
         Không điền は, が, を ngay sau も. 速い (tốc độ) và 早い (sớm) khác nghĩa, không cùng là đáp án.\n\
         - Bài matching: mỗi vế trái chỉ hợp đúng một vế phải; không ghép với số lần hay số lượng trần \
         (一週間に – 三回). Mẫu là một trợ từ thì mọi cặp phải có trợ từ đó trong câu (学校に行きます, không phải \
         学校).\n\
         - hint_vi KHÔNG hiện lúc hỏi (người học phải xin mới thấy): riêng câu tiếng Nhật phải đủ để chỉ có \
         một đáp án. Câu đã có đủ danh từ trước chỗ trống (駅までバス＿＿行きます, không phải 駅まで＿＿行きます). \
         Phương án nhiễu có は hay が thì câu phải có sẵn chủ ngữ (わたしは兄＿＿釣りに行きます).\n\
         - feedback_vi viết bằng tiếng Việt, chỉ trích tiếng Nhật ngắn.\n\
         - Bài matching: vế trái là cụm hoặc câu tiếng Nhật, vế phải là nghĩa tiếng Việt, hoặc câu hỏi đi với \
         câu trả lời; không ghép hai nửa câu tiếng Nhật.\n\
         - がてら đi sau danh từ hoặc thân ます (散歩がてら, 訪ねがてら).\n\
         - Mỗi bài một câu và một tình huống khác nhau, từ vựng khác nhau; không lặp lại cùng một câu ở hai \
         dạng bài.\n\
         - Câu phải tự nhiên, là câu người Nhật thật sự nói. はし viết bằng kana dễ hiểu là đũa: qua cầu nói \
         橋を渡ります, không nói はしで行きます. Phương tiện thì dùng 電車, バス, 自転車, 車.\n\
         - Đúng nghĩa của mẫu, không chỉ đúng trợ từ: mẫu で phương tiện thì không lấy câu で nơi chốn (台所で焼きます); \
         mẫu に nơi tồn tại chỉ đi với あります/います (công viên có người đang chơi là 公園で遊んでいます, không phải に).\n\
         - Bài điền に hay へ ngay trước 行きます, 来ます, 帰ります: answers ghi đủ cả に và へ.\n\
         - Không để trợ từ ghép với は hay も (へは, には, では) làm phương án nhiễu cho chính trợ từ đó: \
         学校へは行きます vẫn đúng.\n"
    ));
    if !input.keep.is_empty() {
        out.push_str(
            "\nMẫu này đã có các bài sau và vẫn dùng tiếp. Soạn thêm bài MỚI để lần ôn sau không gặp lại câu cũ: \
             khác câu, khác danh từ và động từ, khác tình huống; ưu tiên dạng bài còn ít:\n",
        );
        for k in &input.keep {
            out.push_str(&format!("- {k}\n"));
        }
    }
    if !input.avoid.is_empty() {
        out.push_str(
            "\nCác bài sau của mẫu này đã bị gỡ vì sai đề; không soạn lại bài giống hoặc cùng kiểu lỗi:\n",
        );
        for a in &input.avoid {
            out.push_str(&format!("- {a}\n"));
        }
    }
    out
}

pub fn mistake_analysis(input: &MistakeInput) -> String {
    let categories: Vec<String> = CATEGORIES
        .iter()
        .map(|(code, label)| format!("- {code}: {label}"))
        .collect();
    let mut out = String::new();
    out.push_str(
        "Bạn là Lingora Coach, trợ lý của một người Việt đang học tiếng Nhật. Tự xưng “em”, gọi người \
         học là “sếp”, không viết “bạn” hay “người học”.\n",
    );
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nNgười học vừa trả lời sai một câu về {kind} “{subject}” (cấp JLPT {level}; nghĩa: {meaning}).\n\
         Dạng bài: {ty}\nCâu hỏi: {question}\nĐáp án đúng: {expected}\nNgười học đã trả lời: {given}\n\n\
         Nhóm lỗi (chọn đúng MỘT mã):\n{cats}\n\n\
         Mẫu ngữ pháp có thể bị nhầm (chỉ dùng khi nhóm lỗi là confusable; chỉ chọn id trong danh sách này):\n{cands}\n\n",
        kind = input.item_kind,
        subject = input.subject,
        level = level_text(input.level),
        meaning = if input.meaning.is_empty() {
            "(chưa có)"
        } else {
            input.meaning.as_str()
        },
        ty = input.exercise_type,
        question = input.question,
        expected = input.expected,
        given = input.given,
        cats = categories.join("\n"),
        cands = candidate_lines(&input.candidates),
    ));
    out.push_str(
        "Khuôn JSON:\n\
         {\n\
           \"category\": \"mã nhóm lỗi\",\n\
           \"cause_vi\": \"một đến hai câu tiếng Việt: vì sao sếp sai và một điểm để nhớ\",\n\
           \"confused_pattern_id\": id của mẫu bị nhầm nếu category là confusable, ngược lại null\n\
         }\n\n\
         Yêu cầu:\n\
         - cause_vi: app đã hiện câu trả lời và đáp án đúng ngay bên cạnh, nên đừng chỉ nhắc lại “đúng là …, \
         không phải …”. Nói điều giúp nhớ: chỗ khác nhau nằm ở âm nào và vì sao dễ lẫn (âm dài viết お hay う, \
         âm đục, âm ngắt, cách đọc riêng của cả từ không ghép từ từng chữ, lẫn với một từ khác), hoặc nghĩa \
         bị lẫn với từ nào. Chỉ nói quy tắc bạn chắc chắn đúng; không chắc thì chỉ nêu đúng chỗ khác nhau.\n\
         - Câu trả lời ghi “(xem đáp án)”: chưa biết nguyên nhân, chỉ nói điểm cần nhớ của câu đó, không trách.\n\
         - Chỉ chọn confusable khi người học dùng (hoặc chọn) một mẫu khác thay cho mẫu cần dùng và mẫu đó có trong danh sách ứng viên.\n\
         - Không có ứng viên phù hợp thì chọn nhóm lỗi khác và để confused_pattern_id là null.\n",
    );
    out
}

pub fn grammar_contrast(input: &ContrastInput) -> String {
    let side = |s: &super::schema::ContrastSide| {
        format!(
            "- id {}: {} — nghĩa tiếng Anh: {}; giải thích hiện có: {}",
            s.id,
            s.pattern,
            if s.meaning_en.is_empty() {
                "(chưa có)"
            } else {
                s.meaning_en.as_str()
            },
            s.explanation_vi.as_deref().unwrap_or("(chưa có)")
        )
    };
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nNgười học hay nhầm hai mẫu ngữ pháp sau:\n{}\n{}\n\n\
         Soạn bài đối chiếu: giải thích sự khác nhau và các bài tập buộc người học phân biệt hai mẫu.\n\n",
        side(&input.a),
        side(&input.b)
    ));
    out.push_str(&format!(
        "Khuôn JSON:\n\
         {{\n\
           \"explanation_vi\": \"so sánh hai mẫu bằng tiếng Việt: khác nhau ở đâu, khi nào dùng mẫu nào; tối đa {max} ký tự\",\n\
           \"exercises\": [{{\"about_id\": id của mẫu mà bài này luyện (một trong hai id trên), \"exercise\": bài}}]\n\
         }}\n\n",
        max = MAX_EXPLANATION_CHARS
    ));
    out.push_str(&exercise_schema_text());
    out.push_str(&format!(
        "\nYêu cầu:\n\
         - 2 đến 4 bài; có bài cho cả hai mẫu; mỗi bài chỉ có một đáp án đúng theo mẫu được hỏi (about_id) và mẫu còn lại phải là đáp án sai.\n\
         - Mọi bài đều có hint_vi bằng tiếng Việt. Chỗ trống viết là {BLANK}.\n"
    ));
    out
}

pub fn grammar_reexplain(input: &ReexplainInput) -> String {
    let causes = if input.causes.is_empty() {
        "(chưa có)".to_string()
    } else {
        input
            .causes
            .iter()
            .map(|c| format!("- {c}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nMẫu ngữ pháp: {} (cấp JLPT {}). Nghĩa tiếng Anh: {}.\n\
         Giải thích hiện có (người học vẫn sai): {}\n\n\
         Người học đã sai nhiều lần ở nhóm lỗi “{}”. Nguyên nhân của vài lần gần nhất:\n{}\n\n\
         Hãy giảng lại mẫu này theo một cách KHÁC giải thích hiện có (ví dụ khác, so sánh khác, mẹo nhớ khác), tập trung vào đúng nhóm lỗi đó.\n\n",
        input.pattern,
        level_text(input.level),
        if input.meaning_en.is_empty() {
            "(chưa có)"
        } else {
            input.meaning_en.as_str()
        },
        input.explanation_vi,
        input.category_label,
        causes
    ));
    out.push_str(&format!(
        "Khuôn JSON:\n{{\"explanation_alt_vi\": \"cách giảng khác bằng tiếng Việt, có ví dụ tiếng Nhật kèm nghĩa; tối đa {max} ký tự\"}}\n",
        max = MAX_EXPLANATION_CHARS
    ));
    out
}

// ---------------------------------------------------------------------------------------------
// Mốc 4: tài liệu và đọc hiểu

pub fn doc_extract(input: &DocExtractInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str("\n\nĐoạn tài liệu người học muốn học (giữ nguyên, không sửa):\n<<<\n");
    out.push_str(&input.text);
    out.push_str("\n>>>\n\n");
    out.push_str(
        "Mẫu ngữ pháp đã có trong danh sách của kho, có thể xuất hiện trong đoạn (chỉ chọn id trong danh sách này):\n",
    );
    out.push_str(&candidate_lines(&input.grammar));
    out.push_str(&format!(
        "\n\nKhuôn JSON:\n\
         {{\n\
           \"words\": [{{\"surface\": \"từ đúng như viết trong đoạn (kể cả dạng đã chia)\", \"written\": \"dạng từ điển, viết như trong từ điển\", \"reading\": \"cách đọc dạng từ điển bằng hiragana\"}}],\n\
           \"grammar_ids\": [id các mẫu trong danh sách trên thật sự được dùng trong đoạn],\n\
           \"grammar_unlisted\": [\"mẫu ngữ pháp đáng học có trong đoạn nhưng KHÔNG có trong danh sách trên\"]\n\
         }}\n\n\
         Yêu cầu:\n\
         - Tối đa {MAX_DOC_WORDS} từ đáng học (danh từ, động từ, tính từ, trạng từ); bỏ trợ từ, tên riêng, số, ký hiệu.\n\
         - \"surface\" phải chép đúng nguyên văn một đoạn chữ có trong tài liệu.\n\
         - \"written\" và \"reading\" là dạng từ điển (ví dụ surface 食べました → written 食べる, reading たべる).\n\
         - Không bịa id mẫu; mẫu không có trong danh sách thì ghi vào grammar_unlisted.\n"
    ));
    out
}

pub fn doc_item_enrich(input: &DocItemInput) -> String {
    let sentences: Vec<String> = input.sentences.iter().map(|s| format!("- {s}")).collect();
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    let is_grammar = input.kind == crate::content::KIND_GRAMMAR;
    if is_grammar {
        out.push_str(&format!(
            "\n\nMẫu ngữ pháp: {} (cấp JLPT {}). Nghĩa tiếng Anh theo dữ liệu gốc: {}.\n",
            input.written,
            level_text(input.level),
            if input.meanings_en.is_empty() {
                "(chưa có)".to_string()
            } else {
                input.meanings_en.join("; ")
            }
        ));
    } else {
        out.push_str(&format!(
            "\n\nTừ: {} (đọc: {}). Nghĩa tiếng Anh theo JMdict: {}.\n",
            input.written,
            input.reading,
            json_list(&input.meanings_en)
        ));
    }
    out.push_str("Người học gặp mục này trong tài liệu của mình, ở các câu sau (nguyên văn):\n");
    out.push_str(&sentences.join("\n"));
    out.push_str("\n\nSoạn nội dung theo đúng nghĩa mà mục này mang trong các câu trên.\n\n");
    if is_grammar {
        out.push_str("Khuôn JSON:\n{\n  \"meanings_vi\": [\"1 đến 4 nghĩa tiếng Việt ngắn của mẫu, nghĩa trong tài liệu trước\"],\n  \"examples\": [{\"ja\": \"câu tiếng Nhật\", \"reading\": \"cách đọc cả câu bằng hiragana\", \"vi\": \"bản dịch tiếng Việt\"}],\n  \"exercises\": [bài, bài, ...]\n}\n");
        out.push_str(&exercise_schema_text());
        out.push_str(&format!(
            "\nYêu cầu:\n\
             - 1 đến {MAX_EXAMPLES} câu ví dụ; ít nhất một câu chép NGUYÊN VĂN một câu trong danh sách trên (tối đa {MAX_DOC_SENTENCE_CHARS} ký tự); mọi câu ví dụ đều dùng mẫu này.\n\
             - {MIN_DOC_EXERCISES} đến {MAX_DOC_EXERCISES} bài tập luyện mẫu này, dựa vào ngữ cảnh của tài liệu; mọi bài đều có hint_vi bằng tiếng Việt.\n"
        ));
    } else {
        out.push_str(&format!(
            "Khuôn JSON:\n\
             {{\n\
               \"meanings_vi\": [\"1 đến {max_m} nghĩa tiếng Việt, nghĩa dùng trong tài liệu trước\"],\n\
               \"examples\": [\n\
                 {{\n\
                   \"ja\": \"câu tiếng Nhật\",\n\
                   \"reading\": \"cách đọc cả câu bằng hiragana\",\n\
                   \"vi\": \"bản dịch tiếng Việt\",\n\
                   \"tokens\": [{{\"surface\": \"đúng như trong câu\", \"base\": \"dạng từ điển\", \"reading\": \"cách đọc dạng từ điển bằng kana\", \"kind\": \"content hoặc function\"}}]\n\
                 }}\n\
               ]\n\
             }}\n\n\
             Yêu cầu:\n\
             - 1 đến {MAX_EXAMPLES} câu ví dụ; ít nhất một câu chép NGUYÊN VĂN một câu trong danh sách trên (tối đa {MAX_DOC_SENTENCE_CHARS} ký tự).\n\
             - tokens tách câu thành từng thành phần theo thứ tự; ghép mọi \"surface\" lại phải ra đúng nguyên câu \"ja\", kể cả dấu câu.\n\
             - kind = \"content\" cho danh từ, động từ, tính từ, trạng từ, đại từ; \"function\" cho trợ từ, trợ động từ, đuôi です/ます, dấu câu.\n\
             - Phải có một thành phần \"content\" có base đúng bằng \"{w}\" hoặc \"{r}\" và reading đúng bằng \"{r}\".\n",
            max_m = MAX_MEANINGS_WORD,
            w = input.written,
            r = input.reading,
        ));
    }
    out
}

/// Độ dài nên nhắm tới khi viết đoạn văn (nằm giữa khoảng cho phép, để lệch vài chục ký tự vẫn đạt).
const PASSAGE_TARGET_LOW: usize = 220;
const PASSAGE_TARGET_HIGH: usize = 300;

pub fn reading_passage(input: &ReadingInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    let question_rule =
        "- 2 đến 3 câu hỏi đọc hiểu, mỗi câu đúng một đáp án dựa vào nội dung đoạn văn; \
         câu hỏi viết bằng tiếng Nhật dễ (stem), hint_vi là bản dịch tiếng Việt của câu hỏi.\n";
    let question_schema = "{\"type\": \"choice\", \"stem\": \"câu hỏi\", \"hint_vi\": \"câu hỏi bằng tiếng Việt\", \"correct\": \"đáp án đúng\", \"distractors\": [\"đúng 3 phương án sai, khác nhau, khác đáp án đúng\"]}";
    // Khuôn v2: đoạn văn trả theo từng câu (bản dịch, từ để tra và furigana) và câu dẫn chứng.
    let sentence_schema = "{\"ja\": \"một câu tiếng Nhật\", \"vi\": \"bản dịch tiếng Việt của câu\", \"words\": [{\"surface\": \"từ đúng như viết trong câu\", \"base\": \"dạng từ điển\", \"reading\": \"cách đọc của surface bằng hiragana\"}]}";
    let sentence_rule = format!(
        "- sentences: chia đoạn văn thành từng câu theo đúng thứ tự (tối đa {max} câu, mỗi câu tối đa {ja_max} ký tự); ghép các ja lại phải ra đúng đoạn văn.\n\
         - words: các từ có nghĩa trong câu (danh từ, động từ, tính từ, phó từ; bỏ trợ từ), theo thứ tự xuất hiện, tối đa {words} từ mỗi câu; ưu tiên từ có chữ Hán. surface viết đúng như trong câu (kể cả dạng đã chia), base là dạng từ điển (食べました → 食べる), reading là cách đọc của surface bằng hiragana (食べました → たべました).\n\
         - evidence: với mỗi câu hỏi theo thứ tự, chỉ số câu (đếm từ 0 trong sentences) chứa thông tin để trả lời.\n",
        max = crate::content::reading::MAX_SENTENCES,
        ja_max = crate::ai::schema::MAX_READING_SENTENCE_CHARS,
        words = crate::content::reading::MAX_WORDS_PER_SENTENCE,
    );
    if let Some(excerpt) = &input.excerpt {
        out.push_str(
            "\n\nĐoạn văn trích từ tài liệu của người học (giữ nguyên, không sửa):\n<<<\n",
        );
        out.push_str(excerpt);
        out.push_str("\n>>>\n\n");
        out.push_str(&format!(
            "Khuôn JSON:\n\
             {{\n\
               \"title\": \"tên bài ngắn\",\n\
               \"sentences\": [{sentence_schema}],\n\
               \"questions\": [{question_schema}],\n\
               \"evidence\": [chỉ số câu dẫn chứng của từng câu hỏi]\n\
             }}\n\n\
             Yêu cầu:\n{question_rule}{sentence_rule}\
             - Chép nguyên văn từng câu của đoạn trích vào sentences, không sửa chữ nào. Không có trường passage.\n"
        ));
    } else {
        let items: Vec<String> = input
            .items
            .iter()
            .map(|i| {
                if i.reading.is_empty() || i.reading == i.text {
                    format!("- {} — {}", i.text, i.meaning)
                } else {
                    format!("- {}（{}）— {}", i.text, i.reading, i.meaning)
                }
            })
            .collect();
        out.push_str(&format!(
            "\n\nViết một đoạn văn tiếng Nhật ngắn cấp JLPT {} cho người học, dùng các mục đã học sau:\n{}\n\n",
            level_text(input.level),
            items.join("\n")
        ));
        let easy_level = format!("N{}", input.level.unwrap_or(5));
        out.push_str(&format!(
            "Khuôn JSON:\n\
             {{\n\
               \"title\": \"tên bài ngắn\",\n\
               \"sentences\": [{sentence_schema}],\n\
               \"questions\": [{question_schema}],\n\
               \"evidence\": [chỉ số câu dẫn chứng của từng câu hỏi]\n\
             }}\n\n\
             Yêu cầu:\n\
             - ĐỘ DÀI BẮT BUỘC: các câu ghép lại (đoạn văn) phải có từ {MIN_PASSAGE_CHARS} đến {MAX_PASSAGE_CHARS} ký tự tiếng Nhật (mỗi chữ Hán, mỗi chữ kana, mỗi dấu câu đếm là 1 ký tự). Ít hơn {MIN_PASSAGE_CHARS} ký tự thì app BỎ cả kết quả. Hãy viết khoảng {PASSAGE_TARGET_LOW}–{PASSAGE_TARGET_HIGH} ký tự (khoảng 8–12 câu ngắn) để chắc chắn nằm trong khoảng; đoạn một hai câu là sai.\n\
             - Ngoài các mục trong danh sách, được dùng thêm trợ từ, です/ます và từ rất cơ bản thuộc cấp JLPT {level} hoặc dễ hơn (từ có trong từ điển thông dụng) để đủ độ dài và tự nhiên; không bịa từ, không dùng chữ Hán hay mẫu ngữ pháp khó hơn cấp đó.\n\
             - Đoạn văn tự nhiên, từ vựng dễ; dùng ĐỦ MỌI mục trong danh sách trên; mỗi mục có ít nhất một lần viết đúng nguyên dạng như trong danh sách (chữ viết hoặc cách đọc trong ngoặc), động từ và tính từ giữ dạng từ điển ở lần đó, không chia (ví dụ 行く: 学校に行くのが好きです).\n\
             {question_rule}{sentence_rule}",
            level = easy_level,
        ));
    }
    out
}

/// Lời nhắc cho lần thử lại: lần trước app đã bỏ kết quả vì `reason` (lý do kiểm khuôn).
pub fn with_retry_note(mut prompt: String, reason: &str) -> String {
    prompt.push_str(&format!(
        "\n\nLƯU Ý: lần trả lời trước của bạn bị app bỏ vì: “{reason}”. \
         Lần này sửa đúng lỗi đó, giữ nguyên mọi yêu cầu ở trên và chỉ trả một đối tượng JSON.\n"
    ));
    prompt
}

/// Rà lộ trình hằng tuần (Mốc 5): AI đọc số liệu tuần và đề xuất số phút mỗi ngày; sếp duyệt mới áp dụng.
pub fn plan_review(input: &crate::ai::schema::PlanReviewInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý học tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    let errors = if input.top_errors.is_empty() {
        "không có".to_string()
    } else {
        input
            .top_errors
            .iter()
            .map(|(c, n)| format!("{c}: {n} lần"))
            .collect::<Vec<_>>()
            .join("; ")
    };
    out.push_str(&format!(
        "\n\nSố liệu tuần bắt đầu {} (app tự tính từ lịch sử học thật):\n\
         - Mục tiêu: {}\n\
         - Thời gian đặt mỗi ngày: {} phút; kỹ năng tạm bỏ: {}\n\
         - Mục mới mỗi ngày theo kế hoạch: {}\n\
         - Thời gian học thật trung bình: {:.1} phút/ngày; số ngày có học: {}/7\n\
         - Buổi 5 phút: {} lần chọn “học thêm 5 phút”, {} lần “xong hôm nay”\n\
         - Mục mới đã học trong tuần: {}; tỉ lệ nhớ lại: {}\n\
         - Thẻ đang đến hạn: {}\n\
         - Nhóm lỗi nhiều nhất: {}\n\
         - Ngày dự kiến đạt mục tiêu: {}\n\n",
        input.week_start,
        input.goal,
        input.minutes_per_day,
        if input.skipped_skills.is_empty() {
            "không".to_string()
        } else {
            input.skipped_skills.join(", ")
        },
        input.planned_new_per_day,
        input.avg_minutes,
        input.days_studied,
        input.quick_more,
        input.quick_done,
        input.new_items,
        input
            .recall_percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "chưa có".into()),
        input.due_backlog,
        errors,
        input.eta.clone().unwrap_or_else(|| "chưa ước được".into()),
    ));
    out.push_str(&format!(
        "Đề xuất số phút mỗi ngày cho tuần tới (giữ nguyên nếu đang hợp lý; chỉ trong khoảng một nửa tới gấp đôi {} phút hiện tại). \
         Người học tự duyệt đề xuất, app không tự áp dụng.\n\n\
         Khuôn JSON:\n\
         {{\n\
           \"summary_vi\": \"nhận xét ngắn về tuần qua bằng tiếng Việt, trung tính, không chê (20–600 ký tự)\",\n\
           \"minutes_per_day\": số phút đề xuất,\n\
           \"reason_vi\": \"vì sao đề xuất con số đó (10–400 ký tự)\"\n\
         }}\n",
        input.minutes_per_day
    ));
    out
}

/// Đoạn «bằng chứng tiến bộ» hằng tuần (Mốc 5): đoạn đọc dùng các mục 7 ngày trước sếp chưa biết.
/// Cùng khuôn với bài đọc «từ mục đã học».
pub fn progress_evidence(input: &ReadingInput) -> String {
    let mut out = reading_passage(input);
    out.push_str(
        "- Đây là đoạn “bằng chứng tiến bộ”: mọi mục trong danh sách là mục người học mới biết trong 7 ngày qua; \
         viết sao cho người học thấy mình đọc hiểu được nhờ các mục đó.\n",
    );
    out
}

// ---------------------------------------------------------------------------------------------
// Lingora Coach: nhận định, tổng kết tuần, đổi mục tiêu. Chỉ số liệu code đã tính được gửi đi.

use super::coach_schema::{
    Basis, Candidate as MemoryCandidate, DailyInput, GoalInput, PaceInput, SessionInput,
    UnitsInput, WeeklyInput,
};
use crate::coach::eligibility::Eligibility;

/// Phiên bản lời nhắc của các việc Coach (lưu cạnh mỗi lời Coach để biết lời nào sinh từ lời nhắc nào).
pub const COACH_SESSION_PROMPT_VERSION: i64 = 3;
pub const COACH_DAILY_PROMPT_VERSION: i64 = 2;
pub const COACH_GOAL_PROMPT_VERSION: i64 = 1;

/// Lưu ý đi kèm mọi văn mẫu: học giọng và cách lập luận, không chép số liệu.
const EXAMPLE_NOTE: &str = "Văn mẫu dưới đây (từ `docs/coach-mau.md`) chỉ để bạn học giọng và cách lập \
luận: quan sát một hai dữ kiện cụ thể → ý nghĩa → quyết định của hôm nay và lý do → một việc làm được \
ngay. Mọi con số và tên mục trong văn mẫu là minh hoạ; chỉ dùng số liệu ở mục “Số liệu”.";

/// Văn mẫu cho lời chào đầu ngày (mẫu 3, 4, 5 của `docs/coach-mau.md`, viết lại theo ba lớp: con số do
/// app hiển thị) và những câu không được nói.
const DAILY_EXAMPLES: &str = "\
Văn mẫu 1 (ngày thứ hai, lịch ôn nhẹ):\n\
  title: “Hôm nay là cơ hội để tiến thêm một bước”\n\
  insight (early_learning): “Hôm qua sếp đã bắt đầu hành trình N2.”\n\
  strategy (learn_new): “Sáng nay lịch ôn nhẹ, nên chúng ta có thể dành nhiều thời gian hơn cho kiến \
thức mới.”\n\
Văn mẫu 2 (còn lỗ hổng):\n\
  title: “Hôm nay tập trung củng cố”\n\
  insight: null\n\
  strategy (consolidate_first): “Em muốn hoàn thành phần lấp lỗ hổng trước khi mở rộng kiến thức mới. \
Hiện chưa đủ dữ liệu để tăng tốc độ học.”\n\
Văn mẫu 3 (tiếp nối buổi trước):\n\
  insight (recent_mistakes): “Buổi trước sếp nhớ được cách đọc của 以上 nhưng còn sai nghĩa, còn 変わる \
phải dùng gợi ý.”\n\
  strategy (consolidate_first): “Em sẽ cho hai từ này quay lại trong lượt ôn để kiểm tra khả năng tự \
nhớ, thay vì lặp lại bài trắc nghiệm cũ.”\n\
Không được nói (và vì sao):\n\
- “Sếp có 7 thẻ đến hạn; em đề xuất ôn trước rồi học mới.” (chỉ đọc lại một con số, không có lý do; \
con số do app hiển thị)\n\
- “Nhịp học trong tuần còn thưa…”, “Tần suất học chưa ổn định…” khi loại habit_consistency chưa đủ dữ \
liệu (tính cả những ngày trước khi bắt đầu)\n\
- “Cố lên, bạn làm rất tốt!” (khen không căn cứ, sai xưng hô)\n";

/// Văn mẫu cho nhận xét sau buổi học (mẫu 6, 8 của `docs/coach-mau.md`), theo ba lớp.
const SESSION_EXAMPLES: &str = "\
Văn mẫu 1:\n\
  insight (recent_mistakes): “Sếp đã nhớ đúng cách đọc かける và いじょう; nghĩa của 以上 vẫn cần củng \
cố, còn 変わる đã phải sử dụng gợi ý.”\n\
  strategy (consolidate_first): “Em đề xuất kiểm tra lại hai từ này trong những lượt ôn thích hợp trước \
khi học thêm từ mới.”\n\
Văn mẫu 2:\n\
  insight (skill_weakness): “Sếp làm khá tốt phần nhận diện nghĩa, nhưng khi tự nhập cách đọc thì cần \
nhiều thời gian hơn.”\n\
  strategy (review_then_new): “Em muốn tăng nhẹ bài gõ kana trong những buổi tiếp theo, thay vì tăng số \
lượng từ mới.”\n\
Văn mẫu 3:\n\
  insight (skill_strength): “Khả năng ghi nhớ đang tốt và vẫn còn thời gian trong ngân sách học.”\n\
  strategy (learn_new): “Có thể thử thêm một từ mỗi ngày; em sẽ xem lại sau một tuần.”\n";

/// Mô tả cổng dữ liệu cho lời nhắc: trạng thái người học, loại nhận định được và không được đưa ra,
/// chiến lược được chọn.
fn eligibility_text(el: &Eligibility) -> String {
    let l = &el.learner;
    let mut out = format!(
        "Trạng thái người học (app tính): vòng đời “{}”{}; tình trạng học tập “{}”.\n",
        l.lifecycle.label(),
        match l.age_days {
            Some(n) => format!(
                " (ngày thứ {n} từ khi bắt đầu, có học {}/{} ngày gần nhất)",
                l.observed_study_days, l.study_window
            ),
            None => String::new(),
        },
        l.condition.label()
    );
    out.push_str(
        "Loại nhận định ĐƯỢC đưa ra (`insight.type` phải là một trong các loại này; `evidence_keys` chỉ \
         gồm mã sự kiện ghi kèm loại đó):\n",
    );
    if el.insights.is_empty() {
        out.push_str("- (không có: để `insight` là null)\n");
    }
    for i in &el.insights {
        out.push_str(&format!(
            "- {} ({}): {}\n",
            i.kind.code(),
            i.kind.label(),
            i.keys.join(", ")
        ));
    }
    if !el.ineligible.is_empty() {
        let list: Vec<String> = el
            .ineligible
            .iter()
            .map(|t| format!("{} ({})", t.code(), t.label()))
            .collect();
        out.push_str(&format!(
            "Loại nhận định CHƯA đủ dữ liệu: không được kết luận gì thuộc các loại này, dù diễn đạt bằng \
             cách nào: {}.\n",
            list.join("; ")
        ));
    }
    let strategies: Vec<String> = el
        .strategies
        .iter()
        .map(|s| format!("{} ({})", s.code(), s.label()))
        .collect();
    out.push_str(&format!(
        "Chiến lược được chọn (`strategy.type`): {}.\n",
        strategies.join("; ")
    ));
    out
}

/// Khuôn thẻ «Hôm nay» ba lớp (chung cho lời chào đầu ngày và nhận xét sau buổi học).
const BRIEF_SCHEMA: &str = "\"brief\": {\"title\": \"tiêu đề 5–80 ký tự\", \
\"insight\": null hoặc {\"type\": \"một loại nhận định ĐƯỢC đưa ra\", \"text\": \"1–2 câu, 15–240 ký tự\", \
\"evidence_keys\": [\"mã sự kiện của loại đó\"]}, \
\"strategy\": {\"type\": \"một chiến lược được chọn\", \"text\": \"1–2 câu, 10–300 ký tự: hôm nay làm gì \
trước và vì sao\", \"evidence_keys\": [\"mã sự kiện\"]}}";

/// Lưu ý về lớp số liệu trực tiếp: app hiển thị con số và nút bắt đầu ngay dưới lời của AI.
const LIVE_NOTE: &str = "Ngay dưới lời của bạn, app tự hiển thị con số sống (thẻ đến hạn, thẻ lấp lỗ \
hổng, bài mới theo loại, đã xong buổi học ngắn chưa) và nút bắt đầu. Vì vậy trong `title`, `insight.text`, \
`strategy.text`: không viết chữ số nào (tên cấp như N2 thì được), không lặp lại con số, không viết lời \
mời bắt đầu. Không khen chung chung (“tuyệt vời”, “cố lên”).";

/// Luật chung của mọi việc Coach (xưng hô, cổng dữ liệu, căn cứ).
const COACH_RULES: &str = concat!(
    "\
Bạn là Lingora Coach, trợ lý của một người Việt đang học tiếng Nhật. Trong mọi chữ bạn viết: tự xưng \
“em”, gọi người học là “sếp”, không dùng “bạn”; giọng thân thiện, trung thực, ngắn gọn, không phô \
trương, không dùng biểu tượng cảm xúc.\n\
LUẬT BẮT BUỘC:\n\
- Chỉ dùng các sự kiện trong mục “Số liệu” bên dưới; mỗi sự kiện có mã (key). Không tự bịa số liệu, \
không nhắc con số nào ngoài các sự kiện đó.\n\
- Không khen và không chê khi không có sự kiện làm căn cứ. Không gán điểm yếu hay điểm mạnh mà số \
liệu chưa nói.\n\
- Tuyệt đối không nhắc tới chủ đề trong mục “Chưa đủ dữ liệu”: không nhận định gì về chúng.\n\
- Mọi nhận định, thẻ, tổng kết phải kèm `evidence_keys`: mảng 1–5 mã sự kiện (chỉ dùng mã có trong \
“Số liệu”) làm căn cứ. App tự gắn con số vào căn cứ, bạn không viết số vào đó.\n\
- Số liệu ghi “sai 1 lần” thì chỉ được nói là sai một lần (bằng chữ), không nói “chưa nhớ”, “còn yếu”: \
một lần sai có thể là lỡ tay.\n\
- Bạn chỉ đề xuất, không tự đổi lịch ôn, không sửa dữ liệu học; mọi thay đổi chiến lược do sếp duyệt.\n\
- Không viết lại các nhận định đã có ở mục “Nhận định gần đây”.",
    "\n- ",
    quote_rule!()
);

fn basis_text(b: &Basis) -> String {
    let mut out = String::from("Số liệu (app tự tính từ lịch sử học thật):\n");
    if b.facts.is_empty() {
        out.push_str("- (chưa có sự kiện đủ dữ liệu)\n");
    }
    for f in &b.facts {
        out.push_str(&format!(
            "- [{}] {}: {} (cỡ mẫu {})\n",
            f.key, f.label, f.value, f.n
        ));
    }
    out.push_str("Chưa đủ dữ liệu (không được nhận định): ");
    if b.missing_topics.is_empty() {
        out.push_str("không có");
    } else {
        out.push_str(&b.missing_topics.join(", "));
    }
    out.push('\n');
    out
}

fn recent_text(items: &[String]) -> String {
    if items.is_empty() {
        "Nhận định gần đây: chưa có.\n".to_string()
    } else {
        let list = items
            .iter()
            .map(|t| format!("- {t}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("Nhận định gần đây:\n{list}\n")
    }
}

fn candidates_text(c: &[MemoryCandidate]) -> String {
    if c.is_empty() {
        return "Mục trí nhớ do app dựng: không có (để `entries` là []).\n".to_string();
    }
    let list = c
        .iter()
        .map(|c| {
            format!(
                "- id \"{}\" ({}): \"{}\" — căn cứ: {}",
                c.id, c.kind, c.text, c.evidence
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Mục trí nhớ do app dựng (căn cứ đã có sẵn); bạn chỉ diễn đạt lại cho tự nhiên, giữ đúng ý:\n{list}\n"
    )
}

const INSIGHT_SCHEMA: &str = "{\"kind\": \"strength|weakness|habit|method|progress\", \
\"text\": \"một câu 15–240 ký tự\", \"evidence_keys\": [\"mã sự kiện\"]}";

/// Coach xem lại buổi học vừa xong: thẻ «Hôm nay», 0–3 nhận định, trí nhớ.
pub fn coach_session(input: &SessionInput) -> String {
    let when = match input.trigger.as_str() {
        "quick" => "sếp vừa xong một buổi 5 phút",
        _ => "sếp vừa trả lời thêm một loạt câu ôn",
    };
    let mut out = String::new();
    out.push_str(COACH_RULES);
    out.push_str(&format!(
        "\n\nDịp này: {when}. Hãy viết thẻ “Hôm nay” cho phần còn lại của hôm nay (nhận định về buổi vừa \
         xong và chiến lược tiếp theo), tối đa 3 nhận định mới và diễn đạt lại trí nhớ.\n\
         {}\n\
         Mục tiêu: {}. Phút mỗi ngày: {}. Thẻ đang đến hạn: {}. Đang nghỉ: {}.\n",
        last_day_text(input.last_day_ago),
        input.goal.as_deref().unwrap_or("chưa đặt"),
        input
            .minutes_per_day
            .map_or("chưa đặt".to_string(), |m| m.to_string()),
        input.due_now,
        input
            .break_days
            .map_or("không".to_string(), |d| format!("{d} ngày")),
    ));
    out.push('\n');
    out.push_str(&basis_text(&input.basis));
    out.push_str(&eligibility_text(&input.eligibility));
    out.push_str(&recent_text(&input.recent_insights));
    out.push_str(&candidates_text(&input.candidates));
    out.push('\n');
    out.push_str(LIVE_NOTE);
    out.push_str(
        "\nNhận xét giá trị của chính buổi vừa xong, đừng chỉ liệt kê lại lỗi cũ. Mục trong \
         recovered_today (từng sai, hôm nay tự trả lời đúng không cần gợi ý) không nêu như điểm yếu \
         hiện tại: nối hai dữ kiện (trước đây sai, hôm nay tự nhớ được) và nói sẽ kiểm lại ở lần ôn sau \
         khoảng nghỉ, chưa kết luận là đã vững. Gọi từ bằng chữ Nhật như trong số liệu (大人), không \
         đổi sang âm Hán Việt.\n",
    );
    out.push_str(
        "\nNhận định trong `insights` cũng theo cổng dữ liệu: `strength` cần loại skill_strength, \
         `weakness` cần skill_weakness hoặc recent_mistakes, `habit` cần habit_consistency, `progress` cần \
         weekly_trend hoặc long_term_ability; `evidence_keys` chỉ gồm mã của các loại đó.\n\n",
    );
    out.push_str(EXAMPLE_NOTE);
    out.push('\n');
    out.push_str(SESSION_EXAMPLES);
    out.push_str(&format!(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
         {{\n\
           {BRIEF_SCHEMA},\n\
           \"insights\": [{INSIGHT_SCHEMA}],  // 0–3 phần tử; [] nếu không có gì đáng nói\n\
           \"memory\": {{\"entries\": [{{\"id\": \"id mục trí nhớ ở trên\", \"text\": \"10–200 ký tự\"}}], \"current_strategy\": null hoặc \"một câu 10–300 ký tự về cách học đang theo\"}}\n\
         }}\n"
    ));
    out
}

/// Câu nói rõ buổi học gần nhất là khi nào, để Coach không gọi nhầm là «hôm qua».
fn last_day_text(ago: Option<i64>) -> String {
    match ago {
        Some(1) => "Buổi học gần nhất là hôm qua nên được nói “hôm qua”.".into(),
        Some(n) => format!(
            "Buổi học gần nhất cách hôm nay {n} ngày, hôm qua sếp không học: gọi là “buổi gần nhất”, \
             không nói “hôm qua”, không trách."
        ),
        None => "Chưa có buổi học nào trước hôm nay: không nói “hôm qua”.".into(),
    }
}

/// Coach chào đầu ngày: nối buổi trước với kế hoạch hôm nay (code đã tính), nói quyết định và lý do.
pub fn coach_daily(input: &DailyInput) -> String {
    let p = &input.plan;
    let mut out = String::new();
    out.push_str(COACH_RULES);
    out.push_str(&format!(
        "\n\nDịp này: sếp vừa mở app lần đầu trong ngày {} ({}). Hãy viết thẻ “Hôm nay”: một nhận định nối \
         buổi học gần nhất với hôm nay (nếu có loại phù hợp) và chiến lược của hôm nay kèm lý do. Thẻ chỉ \
         dùng trong hôm nay nên được nói “hôm nay”. {}\n\
         Mục tiêu: {}. Phút mỗi ngày: {}. Chiến lược đang theo: {}. Đang nghỉ: {}.\n\
         Kế hoạch hôm nay (app đã tính): {} thẻ ôn đến hạn, {} thẻ lấp lỗ hổng, {} thẻ mới gồm {} từ, {} chữ, \
         {} mẫu; {}.\n\
         Khi nói về kế hoạch, gọi là “từ mới”, “chữ mới”, “mẫu mới” và “thẻ”; một từ có hai thẻ (nghĩa, \
         cách đọc) nên đừng gọi số thẻ là số từ.\n",
        input.day,
        input
            .day_number
            .map_or("chưa rõ ngày thứ mấy".to_string(), |n| format!("ngày thứ {n} từ khi bắt đầu")),
        last_day_text(input.last_day_ago),
        input.goal.as_deref().unwrap_or("chưa đặt"),
        input
            .minutes_per_day
            .map_or("chưa đặt".to_string(), |m| m.to_string()),
        input.strategy.as_deref().unwrap_or("chưa có"),
        input
            .break_days
            .map_or("không".to_string(), |d| format!("{d} ngày")),
        p.review_left,
        p.gap_left,
        p.new_cards_left,
        p.new_items.words,
        p.new_items.kanji,
        p.new_items.grammar,
        if p.quick_done {
            "đã xong buổi 5 phút hôm nay"
        } else {
            "chưa học hôm nay"
        },
    ));
    out.push('\n');
    out.push_str(&basis_text(&input.basis));
    out.push_str(&eligibility_text(&input.eligibility));
    out.push_str(&recent_text(&input.recent_insights));
    out.push('\n');
    out.push_str(LIVE_NOTE);
    out.push_str("\n\n");
    out.push_str(EXAMPLE_NOTE);
    out.push('\n');
    out.push_str(DAILY_EXAMPLES);
    out.push_str(&format!(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n{{\n  {BRIEF_SCHEMA}\n}}\n"
    ));
    out
}

/// Coach đổi mục tiêu: cập nhật trí nhớ và chiến lược.
pub fn coach_goal(input: &GoalInput) -> String {
    let mut out = String::new();
    out.push_str(COACH_RULES);
    out.push_str(&format!(
        "\n\nDịp này: sếp vừa đổi mục tiêu. Mục tiêu mới: {}. Mục tiêu trước: {}. Phút mỗi ngày: {}. \
         Chiến lược đang áp dụng: {}.\n\
         Hãy cập nhật trí nhớ và viết một câu chiến lược phù hợp mục tiêu mới.\n\n",
        input.goal,
        input.previous_goal.as_deref().unwrap_or("không có"),
        input.minutes_per_day,
        input.active_strategy.as_deref().unwrap_or("chưa có"),
    ));
    out.push_str(&basis_text(&input.basis));
    out.push_str(&recent_text(&input.recent_insights));
    out.push_str(&candidates_text(&input.candidates));
    out.push_str(&format!(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
         {{\n\
           \"insights\": [{INSIGHT_SCHEMA}],  // 0–1 phần tử\n\
           \"memory\": {{\"entries\": [{{\"id\": \"id mục trí nhớ ở trên\", \"text\": \"10–200 ký tự\"}}], \"current_strategy\": \"một câu 10–300 ký tự về chiến lược theo mục tiêu mới\"}}\n\
         }}\n"
    ));
    out
}

/// Coach tổng kết tuần: lời viết quanh số liệu code đã tính, đánh giá đề xuất trước, đề xuất mới (0–1).
pub fn coach_weekly(input: &WeeklyInput) -> String {
    let mut out = String::new();
    out.push_str(COACH_RULES);
    out.push_str(&format!(
        "\n\nDịp này: tổng kết tuần bắt đầu {}. Mục tiêu: {}.\n\n",
        input.week_start,
        input.goal.as_deref().unwrap_or("chưa đặt")
    ));
    out.push_str("Số liệu tuần (so tuần này với tuần trước; app đã tính, bạn không tính lại):\n");
    for m in &input.metrics {
        let show = |v: f64| match m.unit.as_str() {
            "percent" => format!("{:.0}%", v * 100.0),
            "seconds" => format!("{v:.1} giây"),
            "days" => format!("{v:.0} ngày"),
            _ => format!("{v:.0}"),
        };
        out.push_str(&format!(
            "- {}: tuần trước {}, tuần này {}\n",
            m.label,
            show(m.prev),
            show(m.cur)
        ));
    }
    out.push('\n');
    out.push_str(&basis_text(&input.basis));
    match &input.review {
        Some(r) => out.push_str(&format!(
            "\nĐề xuất trước của em đã áp dụng xong: “{}”. App đã đánh giá: kết luận “{}” ({}). \
             Hãy giải thích kết quả này cho sếp ở `review_text` (10–300 ký tự), đúng kết luận trên, \
             không đổi kết luận.\n",
            r.title,
            verdict_vi(&r.verdict),
            r.numbers
        )),
        None => out.push_str("\nKhông có đề xuất trước để đánh giá: `review_text` phải là null.\n"),
    }
    let propose = if !input.can_propose {
        "KHÔNG được đề xuất gì lúc này: `proposal` phải là null.".to_string()
    } else if let Some(m) = input.mix {
        format!(
            "Được đề xuất tối đa MỘT thay đổi, hoặc để `proposal` là null nếu không cần. Tỉ lệ thẻ mới \
             hiện tại (từ vựng : chữ Hán : ngữ pháp) = {} : {} : {}. Đề xuất đổi tỉ lệ (`kind` = \"mix\") \
             phải là số nguyên, tổng đúng 100, mỗi phần từ {} đến {}, mỗi phần đổi không quá {} điểm so \
             với hiện tại, và chỉ đổi phần của loại mục có sự kiện đủ dữ liệu. Hoặc đề xuất phương pháp \
             (`kind` = \"method\", chỉ là chữ, `method_text` 10–300 ký tự). `duration_days` từ {} đến {}.",
            m.words,
            m.kanji,
            m.grammar,
            crate::planner::strategy::MIN_SHARE,
            crate::planner::strategy::MAX_SHARE,
            crate::planner::strategy::MAX_STEP,
            crate::planner::strategy::MIN_DAYS,
            crate::planner::strategy::MAX_DAYS
        )
    } else {
        format!(
            "Được đề xuất tối đa MỘT thay đổi phương pháp (`kind` = \"method\", `mix` là null, chỉ là \
             chữ, `method_text` 10–300 ký tự), hoặc để `proposal` là null. `duration_days` từ {} đến {}.",
            crate::planner::strategy::MIN_DAYS,
            crate::planner::strategy::MAX_DAYS
        )
    };
    out.push('\n');
    out.push_str(&propose);
    out.push_str(
        "\n\nKhuôn JSON (đúng các trường này, không thêm):\n\
         {\n\
           \"headline\": \"tiêu đề tuần 10–120 ký tự, đúng với số liệu\",\n\
           \"wins\": [\"điều tốt có số liệu làm căn cứ, 10–200 ký tự\"],  // 0–3 phần tử\n\
           \"focus\": [\"điều cần chú ý, 10–200 ký tự\"],  // 0–3 phần tử\n\
           \"strategy\": \"một câu 10–300 ký tự về hướng học tuần tới\",\n\
           \"review_text\": null hoặc \"giải thích kết quả đề xuất trước\",\n\
           \"evidence_keys\": [\"mã sự kiện làm căn cứ chung cho tổng kết\"],\n\
           \"proposal\": null hoặc {\"kind\": \"mix|method\", \"title\": \"5–80 ký tự\", \"rationale\": \"20–400 ký tự\", \"evidence_keys\": [\"mã sự kiện\"], \"mix\": {\"words\": số nguyên, \"kanji\": số nguyên, \"grammar\": số nguyên} hoặc null, \"method_text\": null hoặc \"chữ\", \"duration_days\": số nguyên}\n\
         }\n",
    );
    out
}

fn verdict_vi(v: &str) -> &'static str {
    match v {
        "worked" => "có hiệu quả",
        "mixed" => "kết quả lẫn lộn",
        "no_effect" => "chưa thấy tác dụng",
        _ => "còn quá sớm để kết luận",
    }
}

/// Coach so ba phương án nhịp học (đợt 3): AI phân tích và so sánh, mọi con số do bộ mô phỏng tính và
/// chỉ được nhắc bằng mã `{key}` (Grounded Numbers); code điền số lúc hiển thị.
pub fn coach_pace(input: &PaceInput) -> String {
    let mut out = String::new();
    out.push_str(
        "Bạn là Lingora Coach, trợ lý của một người Việt đang học tiếng Nhật. Tự xưng “em”, gọi người \
học là “sếp”, không dùng “bạn”; giọng thân thiện, trung thực, ngắn gọn, không dùng biểu tượng cảm xúc.\n\
Việc: so sánh các phương án nhịp học dưới đây và nói rõ sự đánh đổi. Tăng khối lượng giúp tiếp cận kiến \
thức nhanh hơn nhưng cũng làm tăng lượng ôn những tháng sau; hãy nói được điều đó bằng số liệu của từng \
phương án.\n\
LUẬT BẮT BUỘC:\n\
- KHÔNG viết chữ số nào. Muốn nhắc một con số thì viết đúng mã của nó trong ngoặc nhọn, ví dụ \
{opt1_words_year}; app tự điền số. Chỉ dùng mã có trong mục “Số liệu”.\n\
- Mỗi mã được thay bằng NGUYÊN VĂN giá trị ghi sau dấu hai chấm, đã có sẵn đơn vị. Không viết thêm “từ”, \
“phút”, “ngày”, “chữ Hán”… ngay sau mã. Mã …_year, …_per_day, …_split là cả một cụm nhiều con số: chỉ dùng \
một lần mỗi đoạn; muốn nói riêng một loại thì dùng …_words_year, …_grammar_year, …_kanji_year. Viết xong hãy \
tự thay giá trị vào và đọc lại, câu phải xuôi tai.\n\
- Mỗi lời đánh đổi chỉ chọn hai hoặc ba con số đáng nói nhất, không liệt kê hết. Không đặt câu hỏi, không \
nói tên mã hay từ kỹ thuật (“tín hiệu”, “phương án một năm”).\n\
- Các con số là lượng tiếp cận và tải ôn ước tính, không phải lượng đã thuộc. Không hứa đỗ hay đạt \
trình độ: học hết phạm vi kiến thức không đồng nghĩa với đỗ kỳ thi (app chưa có nghe hiểu và đề thi).\n\
- Không khuyên phương án ghi “vượt ngân sách”. Chỉ khi tín hiệu là “có thể tăng” mới được khuyên tăng \
thời gian; các tín hiệu khác thì recommend là opt0 hoặc none, nhưng bạn vẫn được phân tích mọi phương \
án và khuyên giữ nhịp, bớt kiến thức mới hoặc đổi cách học trong lời.\n\
- Giảm tải không có nghĩa là giảm số phút. Quá tải vì thẻ tồn: giữ số phút, thẻ ôn đi trước, app tự bớt \
mục mới (giảm phút lúc đó làm thẻ tồn nhiều thêm); dùng mã cơ cấu thời gian (…_split) để nói phút ôn \
và phút học mới. Tỉ lệ nhớ giảm: giữ số phút, bớt mục mới, xem lại cách học.\n\
- Bạn chỉ đề xuất; sếp tự chọn và duyệt.\n",
    );
    out.push_str(&format!(
        "\nMục tiêu: {}. Tín hiệu của app: {} ({}).\n\nSố liệu (bộ mô phỏng tính theo lịch ôn FSRS và tỉ lệ nhớ của sếp):\n",
        input.goal,
        match input.signal.as_str() {
            "increase" => "có thể tăng",
            "ease_backlog" => "quá tải vì thẻ tồn, giữ phút và để thẻ ôn đi trước",
            "ease_recall" => "tỉ lệ nhớ giảm, giữ phút và bớt mục mới",
            _ => "giữ",
        },
        input.signal_reason
    ));
    for f in &input.facts {
        out.push_str(&format!("- {{{}}} {}: {}\n", f.key, f.label, f.value));
    }
    out.push_str("\nPhương án:\n");
    for o in &input.options {
        out.push_str(&format!(
            "- {}: {}{}{}\n",
            o.key,
            o.label,
            if o.current {
                " (nhịp hiện tại)"
            } else {
                ""
            },
            if o.feasible {
                ""
            } else {
                " (vượt ngân sách)"
            }
        ));
    }
    out.push_str(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
{\n\
  \"summary\": \"2–3 câu, 40–420 ký tự: so sánh chung và sự đánh đổi\",\n\
  \"options\": [{\"key\": \"mã phương án\", \"tradeoff\": \"1–2 câu, 20–280 ký tự: được gì, đổi lại gì\"}],  // đủ mọi phương án\n\
  \"recommend\": \"mã phương án nên chọn, hoặc none\",\n\
  \"reason\": \"1–2 câu, 20–320 ký tự: vì sao\"\n\
}\n",
    );
    out
}

/// Lời nhắc cho `path_units` v1: nhóm các mục code đã chọn thành Unit theo năng lực.
pub fn path_units(input: &UnitsInput) -> String {
    let mut out = String::new();
    out.push_str(
        "Bạn là Lingora Coach, trợ lý của một người Việt đang học tiếng Nhật. Tự xưng “em”, gọi người \
học là “sếp”, không dùng “bạn”; giọng thân thiện, trung thực, ngắn gọn, không dùng biểu tượng cảm xúc.\n\
Việc: nhóm các mục dưới đây (app đã chọn cho vài ngày học tới) thành các Unit có ý nghĩa sư phạm: những \
từ, chữ Hán và mẫu ngữ pháp dùng được cùng nhau trong một tình huống hoặc một năng lực (giới thiệu bản thân, \
sinh hoạt hằng ngày, nói về thời gian và địa điểm, kể lại một việc…), để sếp gặp lại chúng trong ngữ \
cảnh. Không chia ngẫu nhiên rồi đặt tên chung chung.\n\
LUẬT BẮT BUỘC:\n\
- Mỗi mã mục xuất hiện đúng một lần trong đúng một Unit; không bỏ sót, không thêm mã khác.\n",
    );
    out.push_str(&format!(
        "- Mỗi Unit {}–{} mục; tối đa {} Unit.\n",
        super::coach_schema::UNIT_MIN_ITEMS,
        super::coach_schema::UNIT_MAX_ITEMS,
        input.max_units
    ));
    out.push_str(
        "- Trong một Unit, xếp mục theo thứ tự nên học; mục cần biết trước phải đứng trước mục cần nó.\n\
- Bạn chỉ nhóm và đặt tên trong các mục này; không đổi phạm vi, không đổi lịch ôn. Thứ tự giữa các \
Unit do app giữ theo thứ tự học hiện có.\n\
- title: 3–40 ký tự, tên tình huống hay năng lực (ví dụ “Một ngày của sếp”), không chữ số, không ghi cấp.\n\
- can_do: một câu bắt đầu bằng “Sếp có thể”, năng lực sau Unit, khiêm tốn và kiểm được; không hứa đỗ thi.\n\
- why: 1–2 câu vì sao các mục này học cùng nhau. Không viết chữ số.\n",
    );
    out.push_str(&format!(
        "\nMục tiêu: {}.\n\nMục (mã · loại · chữ · cách đọc · nghĩa):\n",
        input.goal
    ));
    for it in &input.items {
        out.push_str(&format!(
            "- {} · {} · {}{}{}\n",
            it.id,
            match it.kind.as_str() {
                "word" => "từ",
                "grammar" => "mẫu ngữ pháp",
                "kanji" => "chữ Hán",
                other => other,
            },
            it.text,
            it.reading
                .as_deref()
                .map(|r| format!(" · {r}"))
                .unwrap_or_default(),
            it.meaning
                .as_deref()
                .map(|m| format!(" · {m}"))
                .unwrap_or_default(),
        ));
    }
    if !input.prereqs.is_empty() {
        out.push_str("\nCần biết trước (mục trước → mục sau):\n");
        for (a, b) in &input.prereqs {
            out.push_str(&format!("- {a} → {b}\n"));
        }
    }
    out.push_str(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
{\n\
  \"units\": [{\"title\": \"…\", \"can_do\": \"Sếp có thể …\", \"why\": \"…\", \"item_ids\": [mã, …]}]\n\
}\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GrammarInput {
        GrammarInput {
            item_id: 1,
            pattern: "〜が（subject）".into(),
            level: Some(5),
            meaning_en: "marks the subject".into(),
            formation: "Noun + が".into(),
            notes: "Question words take が, never は.".into(),
            example_ja: "雨が降っています。".into(),
            example_en: "It is raining.".into(),
            candidates: Vec::new(),
        }
    }

    #[test]
    fn grammar_enrich_gives_the_source_formation_notes_and_example() {
        let p = grammar_enrich(&input());
        assert!(p.contains("Cách ghép: Noun + が"), "{p}");
        assert!(
            p.contains("Ghi chú: Question words take が, never は."),
            "{p}"
        );
        assert!(
            p.contains("Ví dụ: 雨が降っています。 (It is raining.)"),
            "{p}"
        );
        assert!(p.contains("ghi chú phân biệt"), "{p}");
    }

    #[test]
    fn grammar_enrich_without_source_fields_has_no_source_block() {
        let mut i = input();
        i.pattern = "〜ので".into();
        i.formation.clear();
        i.notes.clear();
        i.example_ja.clear();
        i.example_en.clear();
        let p = grammar_enrich(&i);
        assert!(!p.contains("Tư liệu gốc"), "{p}");
        assert!(!p.contains("ghi chú phân biệt"), "{p}");
    }

    #[test]
    fn grammar_input_from_a_job_saved_before_the_source_fields_still_parses() {
        let old =
            r#"{"item_id":1,"pattern":"〜ので","level":4,"meaning_en":"because","candidates":[]}"#;
        let i: GrammarInput = serde_json::from_str(old).unwrap();
        assert_eq!((i.formation.as_str(), i.notes.as_str()), ("", ""));
    }

    fn reading_input(level: Option<i64>) -> ReadingInput {
        ReadingInput {
            mode: "learned".into(),
            level,
            items: vec![crate::ai::schema::ReadingItem {
                id: 1,
                kind: "word".into(),
                text: "学校".into(),
                reading: "がっこう".into(),
                meaning: "trường".into(),
            }],
            document_id: None,
            excerpt: None,
        }
    }

    #[test]
    fn reading_prompt_states_the_hard_length_and_allows_basic_words_of_the_level() {
        let p = reading_passage(&reading_input(Some(4)));
        assert!(
            p.contains(&format!(
                "từ {MIN_PASSAGE_CHARS} đến {MAX_PASSAGE_CHARS} ký tự tiếng Nhật"
            )),
            "{p}"
        );
        assert!(p.contains("BẮT BUỘC"), "{p}");
        assert!(p.contains("BỎ cả kết quả"), "{p}");
        assert!(p.contains("khoảng 220–300 ký tự"), "{p}");
        assert!(p.contains("cấp JLPT N4 hoặc dễ hơn"), "{p}");
        assert!(p.contains("không bịa từ"), "{p}");
        // Chưa rõ cấp: lấy N5 làm mức dễ.
        assert!(reading_passage(&reading_input(None)).contains("cấp JLPT N5 hoặc dễ hơn"));
    }

    #[test]
    fn every_prompt_asks_for_plain_quotes_instead_of_guillemets() {
        for rules in [RULES, COACH_RULES] {
            assert!(rules.contains("ngoặc kép thường"), "{rules}");
            assert!(rules.contains('\u{ab}'), "nêu rõ ký tự không được dùng");
        }
    }

    #[test]
    fn retry_note_carries_the_validation_error() {
        let p = with_retry_note("yêu cầu gốc".into(), "đoạn văn cần 150–400 ký tự, có 85");
        assert!(p.starts_with("yêu cầu gốc"));
        assert!(p.contains("có 85"), "{p}");
    }
}
