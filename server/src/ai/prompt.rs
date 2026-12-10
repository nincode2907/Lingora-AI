//! Lời nhắc gửi Lingora Coach (qua codex-server). Mỗi loại việc một lời nhắc, ghi rõ khuôn JSON
//! phải trả; app chỉ gửi và nhận chữ.

use super::schema::{
    ContrastInput, DocExtractInput, DocItemInput, GrammarExercisesInput, GrammarInput, KanjiInput,
    MistakeInput, ReadingInput, ReexplainInput, TopicInput, WordInput, MAX_DOC_EXERCISES,
    MAX_DOC_SENTENCE_CHARS, MAX_DOC_WORDS, MAX_EXAMPLES, MAX_EXPLANATION_CHARS, MAX_MEANINGS_KANJI,
    MAX_MEANINGS_WORD, MAX_SENTENCE_CHARS, MIN_DOC_EXERCISES, MIN_EXERCISE_KINDS,
};
use crate::assessment::CATEGORIES;
use crate::content::exercise::BLANK;
use crate::content::grammar::{Candidate, MAX_PREREQUISITES};
use crate::content::reading::{MAX_PASSAGE_CHARS, MIN_PASSAGE_CHARS};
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

// ---------------------------------------------------------------------------------------------
// Mốc 3: ngữ pháp

fn level_text(level: Option<i64>) -> String {
    level
        .map(|l| format!("N{l}"))
        .unwrap_or_else(|| "không rõ".to_string())
}

fn candidate_lines(list: &[Candidate]) -> String {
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
    out.push_str("Các mẫu đã có trong kho mà bạn được chọn làm «cần biết trước» (chỉ chọn id trong danh sách này):\n");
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
         - Nếu có tư liệu gốc ở trên, dựa vào cách ghép và ghi chú đó, không nói trái với chúng; dịch sang tiếng Việt, không chép nguyên văn tiếng Anh.\n",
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
         - 3 đến 8 bài, có ít nhất {MIN_EXERCISE_KINDS} dạng bài khác nhau trong 4 dạng trên.\n\
         - Mọi bài đều có hint_vi bằng tiếng Việt.\n\
         - Câu điền chỗ trống: liệt kê trong answers mọi đáp án đúng, không chỉ đáp án mẫu.\n\
         - Không dùng chỗ trống {BLANK} ở dạng bài khác ngoài choice và cloze.\n"
    ));
    out
}

pub fn mistake_analysis(input: &MistakeInput) -> String {
    let categories: Vec<String> = CATEGORIES
        .iter()
        .map(|(code, label)| format!("- {code}: {label}"))
        .collect();
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nNgười học vừa trả lời sai một câu về {kind} «{subject}» (cấp JLPT {level}; nghĩa: {meaning}).\n\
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
           \"cause_vi\": \"nguyên nhân người học sai, một đến hai câu tiếng Việt\",\n\
           \"confused_pattern_id\": id của mẫu bị nhầm nếu category là confusable, ngược lại null\n\
         }\n\n\
         Yêu cầu:\n\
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
         Người học đã sai nhiều lần ở nhóm lỗi «{}». Nguyên nhân của vài lần gần nhất:\n{}\n\n\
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

pub fn reading_passage(input: &ReadingInput) -> String {
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    let question_rule =
        "- 2 đến 3 câu hỏi đọc hiểu, mỗi câu đúng một đáp án dựa vào nội dung đoạn văn; \
         câu hỏi viết bằng tiếng Nhật dễ (stem), hint_vi là bản dịch tiếng Việt của câu hỏi.\n";
    let question_schema = "{\"type\": \"choice\", \"stem\": \"câu hỏi\", \"hint_vi\": \"câu hỏi bằng tiếng Việt\", \"correct\": \"đáp án đúng\", \"distractors\": [\"đúng 3 phương án sai, khác nhau, khác đáp án đúng\"]}";
    if let Some(excerpt) = &input.excerpt {
        out.push_str("\n\nĐoạn văn trích từ tài liệu của người học (giữ nguyên, không sửa, không chép lại):\n<<<\n");
        out.push_str(excerpt);
        out.push_str("\n>>>\n\n");
        out.push_str(&format!(
            "Khuôn JSON:\n\
             {{\n\
               \"title\": \"tên bài ngắn\",\n\
               \"translation_vi\": \"bản dịch tiếng Việt của cả đoạn\",\n\
               \"questions\": [{question_schema}]\n\
             }}\n\n\
             Yêu cầu:\n{question_rule}\
             - Không có trường passage.\n"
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
        out.push_str(&format!(
            "Khuôn JSON:\n\
             {{\n\
               \"title\": \"tên bài ngắn\",\n\
               \"passage\": \"đoạn văn {MIN_PASSAGE_CHARS}–{MAX_PASSAGE_CHARS} ký tự\",\n\
               \"translation_vi\": \"bản dịch tiếng Việt của cả đoạn\",\n\
               \"questions\": [{question_schema}]\n\
             }}\n\n\
             Yêu cầu:\n\
             - Đoạn văn tự nhiên, từ vựng dễ; dùng ĐỦ MỌI mục trong danh sách trên; mỗi mục có ít nhất một lần viết đúng nguyên dạng như trong danh sách (chữ viết hoặc cách đọc trong ngoặc), động từ và tính từ giữ dạng từ điển ở lần đó, không chia (ví dụ 行く: 学校に行くのが好きです).\n\
             {question_rule}"
        ));
    }
    out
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
         - Buổi 5 phút: {} lần chọn «học thêm 5 phút», {} lần «xong hôm nay»\n\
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
        "- Đây là đoạn «bằng chứng tiến bộ»: mọi mục trong danh sách là mục người học mới biết trong 7 ngày qua; \
         viết sao cho người học thấy mình đọc hiểu được nhờ các mục đó.\n",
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
}
