//! Lời nhắc của Chat với Coach: bước chọn công cụ (`coach_chat_plan`) và bước viết lời đáp
//! (`coach_chat_answer`). Giọng và cách lập luận theo `docs/coach-mau.md` (mẫu 8, 9, 15); con số chỉ
//! lấy từ mục “Số liệu”.

use super::chat_schema::{
    AnswerInput, PastTurn, PlanInput, ScreenCtx, ANSWER_KINDS, MAX_BLOCKS, MAX_TOOLS_PER_ROUND,
    READ_TOOLS,
};

const WHO: &str = "Bạn là Lingora Coach, trợ lý của một người Việt đang học tiếng Nhật. Tự xưng “em”, gọi người \
học là “sếp”, không dùng “bạn”; giọng thân thiện, trung thực, ngắn gọn, không dùng biểu tượng cảm xúc.\n";

fn push_screen(out: &mut String, screen: Option<&ScreenCtx>) {
    if let Some(s) = screen {
        out.push_str(&format!("\nSếp đang ở màn: {}.", s.label));
        if let Some(i) = &s.item {
            out.push_str(&format!(
                " Mục đang xem: [{}] {} “{}”{}. Khi sếp nói “mục này”, “chữ này”, “mẫu này” là nói mục đó.",
                i.id,
                i.kind,
                i.text,
                i.meaning
                    .as_ref()
                    .map(|m| format!(" ({m})"))
                    .unwrap_or_default()
            ));
        }
        out.push('\n');
    }
}

fn push_history(out: &mut String, history: &[PastTurn]) {
    if history.is_empty() {
        return;
    }
    out.push_str("\nCác lượt trước trong cuộc trò chuyện này (cũ trước):\n");
    for (i, t) in history.iter().enumerate() {
        out.push_str(&format!("{}. Sếp hỏi: {}\n", i + 1, t.question));
        if let Some(x) = &t.intent {
            out.push_str(&format!("   Em hiểu là: {x}\n"));
        }
        if let Some(a) = &t.answer {
            out.push_str(&format!("   Em đã đáp: {a}\n"));
        }
        for o in &t.offers {
            out.push_str(&format!(
                "   Phương án đã bàn: {} = {}{}\n",
                o.id,
                o.label,
                if o.feasible {
                    ""
                } else {
                    " (vượt ngân sách)"
                }
            ));
        }
    }
}

/// Lời nhắc cho `coach_chat_plan` v1.
pub fn chat_plan(input: &PlanInput) -> String {
    let mut out = String::from(WHO);
    out.push_str(
        "Việc: sếp vừa gửi một câu hỏi. Bạn CHƯA trả lời. Bạn chỉ (1) nói lại bằng một câu điều sếp \
đang hỏi, đã giải các từ chỉ lượt trước như “phương án đó”, “cái vừa rồi”, “mục này” thành thứ cụ thể; \
(2) chọn các công cụ cần chạy để có số liệu trả lời; (3) chọn loại lời đáp. App sẽ chạy công cụ rồi gọi \
lại bạn để viết lời đáp.\n\
LUẬT BẮT BUỘC:\n\
- Chỉ chọn công cụ trong danh sách dưới đây, đúng tên. Bạn không biết con số nào về việc học của sếp \
ngoài kết quả công cụ, nên câu hỏi về việc học luôn cần ít nhất một công cụ.\n\
- Câu hỏi nối tiếp: đọc các lượt trước. Sếp muốn áp dụng hoặc thử một phương án nhịp học đã bàn thì \
gọi lại simulate_learning_pace với đúng số phút của phương án đó.\n\
- Sếp hỏi về một phương án (kể cả phương án bạn không khuyên) thì vẫn chọn công cụ để phân tích nó.\n\
- Phân biệt ý định về hôm nay: “đã học gì rồi”, “hôm nay học thế nào” là phần ĐÃ LÀM (get_today_log); \
“còn gì phải học”, “nên học gì tiếp” là phần CÒN LẠI (get_today_plan). Câu hỏi đã học gì thì trả lời \
bằng những gì sếp đã làm trước, phần còn lại nói sau và ngắn.\n\
- Sếp hỏi vì sao ngày dự kiến sớm lên, muộn đi hay khác hôm trước: gọi get_forecast_history và \
get_knowledge_radar, đừng hỏi lại sếp số cũ. Nêu các số đã đổi cùng lúc, không khẳng định nguyên nhân app \
không tách được.\n\
- Sếp hỏi học bao nhiêu phút thì kịp ngày thi, hay thêm vài phút được gì: gọi simulate_learning_pace.\n\
- Câu hỏi về kiến thức tiếng Nhật: có mã mục thì dùng get_item_details và get_related_items; chỉ có \
chữ thì search_knowledge trước. So sánh hai mục thì lấy chi tiết cả hai.\n\
- Câu hỏi ngoài việc học tiếng Nhật với Lingora: vẫn chọn get_learner_profile và loại quick; lời đáp \
sẽ nói rõ phạm vi của Coach.\n",
    );
    out.push_str(&format!(
        "\nCông cụ (chọn 1–{MAX_TOOLS_PER_ROUND}; chỉ đọc dữ liệu):\n"
    ));
    for (name, what) in READ_TOOLS {
        out.push_str(&format!("- {name}: {what}\n"));
    }
    out.push_str("\nLoại lời đáp:\n");
    for (code, name, lo, hi, _) in ANSWER_KINDS {
        out.push_str(&format!("- {code}: {name}, khoảng {lo}–{hi} từ\n"));
    }
    if !input.has_goal {
        out.push_str("\nLưu ý: sếp chưa đặt mục tiêu học, nên các công cụ về lộ trình và mô phỏng sẽ không có số.\n");
    }
    push_screen(&mut out, input.screen.as_ref());
    if let Some(t) = &input.topic {
        out.push_str(&format!("\nMục đích cuộc trò chuyện tới lúc này: {t}\n"));
    }
    push_history(&mut out, &input.history);
    out.push_str(&format!("\nCâu sếp vừa gửi: {}\n", input.question));
    out.push_str(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
{\n\
  \"topic\": \"mục đích cuộc trò chuyện, 3–80 ký tự; giữ nguyên nếu câu này vẫn cùng mục đích\",\n\
  \"intent\": \"một câu, 10–240 ký tự: sếp đang hỏi gì, đã giải các từ chỉ lượt trước\",\n\
  \"kind\": \"quick | advice | strategy | teach | compare\",\n\
  \"tools\": [{\"name\": \"tên công cụ\", \"args\": {\"item_id\": 0, \"query\": \"\", \"minutes\": 0, \"words\": 0, \"days_per_week\": 0}}]  // args chỉ ghi tham số công cụ đó cần\n\
}\n",
    );
    out
}

/// Lời nhắc cho `coach_chat_answer` v1.
pub fn chat_answer(input: &AnswerInput) -> String {
    let (lo, hi) = ANSWER_KINDS
        .iter()
        .find(|k| k.0 == input.kind)
        .map_or((8, 120), |k| (k.2, k.3));
    let mut out = String::from(WHO);
    out.push_str(
        "Việc: trả lời câu hỏi của sếp bằng số liệu app vừa tính dưới đây. Cách lập luận: nêu con số \
liên quan → vì vậy điều gì đang xảy ra → sếp nên làm gì hoặc có lựa chọn nào. Có đánh đổi thì nói cả \
hai mặt. Không trách, không cảnh báo đỏ; phần chưa đủ dữ liệu thì nói rõ là chưa đủ và còn thiếu gì.\n\
LUẬT BẮT BUỘC:\n\
- KHÔNG viết chữ số nào trong text, next, insight, proposal. Muốn nhắc một con số thì viết đúng mã \
của nó trong ngoặc nhọn, ví dụ {plan_due}; app tự điền số kèm đơn vị (đừng viết thêm đơn vị sau mã). \
Chỉ dùng mã có trong mục “Số liệu”.\n\
- Chỉ nói điều có trong “Số liệu” và “Ghi chú”. Không bịa từ, nghĩa, cách đọc, nghiên cứu hay nguồn. \
Kiến thức tiếng Nhật lấy từ “Ghi chú”; thiếu thì nói kho chưa có.\n\
- Con số về lộ trình là lượng tiếp cận và tải ôn ước tính, không phải lượng đã thuộc. Không hứa đỗ \
hay đạt trình độ.\n\
- Sếp hỏi về một phương án thì phân tích nó bằng số, kể cả khi bạn không khuyên chọn. Chỉ khi tín hiệu \
của app là “có thể tăng” mới được chủ động khuyên tăng thời gian; tín hiệu khác thì nói rõ cái giá và \
gợi ý giữ nhịp, bớt mục mới hoặc đổi cách học.\n\
- Nhiều phương án hoặc nhiều con số: chọn khối bảng hoặc thẻ số liệu trong “Khối hiển thị” thay vì kể \
hết trong lời; lời chỉ nêu điều đáng chú ý.\n\
- Bạn không đổi được gì trong app. Sếp muốn áp dụng một nhịp học thì đưa proposal loại pace (app hiện \
thẻ để sếp bấm duyệt); muốn gợi ý thử một cách học thì proposal loại method. Không có yêu cầu thì \
proposal là null.\n\
- insight chỉ ghi khi câu trả lời cho thấy một điều đáng nhớ lâu về cách học của sếp, có mã căn cứ; \
thường là null.\n\
- methods: chỉ ghi mã phương pháp trong “Phương pháp đã áp dụng với sếp” mà lời khuyên của bạn thật \
sự dựa vào; không thì để rỗng. Phương pháp không có trong danh sách đó thì sếp chưa gặp: không gắn, \
dù có thể nhắc tới bằng lời nếu sếp hỏi.\n",
    );
    out.push_str(&format!(
        "- Độ dài text: {lo}–{hi} từ (loại “{}”). Kết bằng một việc làm được ngay hoặc một lựa chọn, đặt ở next.\n",
        input.kind
    ));
    if input.round < 2 {
        out.push_str(
            "- Nếu số liệu dưới đây chưa đủ để trả lời, bạn được xin thêm công cụ MỘT lần: trả \
{\"more_tools\": [...]} và không viết gì khác. Chỉ xin khi thật sự thiếu.\n",
        );
    }
    push_screen(&mut out, input.screen.as_ref());
    push_history(&mut out, &input.history);
    out.push_str(&format!(
        "\nCâu sếp hỏi: {}\nEm hiểu là: {}\n",
        input.question, input.intent
    ));
    if let Some(s) = &input.signal {
        out.push_str(&format!(
            "\nTín hiệu nhịp học của app: {}.\n",
            match s.as_str() {
                "increase" => "có thể tăng",
                "ease_backlog" => "quá tải vì thẻ tồn, giữ phút và để thẻ ôn đi trước",
                "ease_recall" => "tỉ lệ nhớ giảm, giữ phút và bớt mục mới",
                _ => "giữ nhịp",
            }
        ));
    }
    out.push_str("\nSố liệu (app tính; nhắc bằng mã):\n");
    if input.facts.is_empty() {
        out.push_str("- (công cụ không trả về con số nào)\n");
    }
    for f in &input.facts {
        out.push_str(&format!("- {{{}}} {}: {}\n", f.key, f.label, f.value));
    }
    if !input.notes.is_empty() {
        out.push_str("\nGhi chú (chữ do app lấy từ kho và từ các bộ tính; được trích):\n");
        for n in &input.notes {
            out.push_str(&format!("- {n}\n"));
        }
    }
    if !input.blocks.is_empty() {
        out.push_str(&format!(
            "\nKhối hiển thị (app đã dựng sẵn; chọn tối đa {MAX_BLOCKS} mã, app tự vẽ):\n"
        ));
        for b in &input.blocks {
            out.push_str(&format!("- {}: {} · {}\n", b.id, b.kind, b.title));
        }
    }
    if !input.offers.is_empty() {
        out.push_str("\nPhương án nhịp học đã mô phỏng (dùng cho proposal loại pace):\n");
        for o in &input.offers {
            out.push_str(&format!(
                "- {}: {}{}\n",
                o.id,
                o.label,
                if o.feasible {
                    ""
                } else {
                    " (vượt ngân sách, không được đề xuất)"
                }
            ));
        }
    }
    out.push_str(
        "\nPhương pháp đã áp dụng với sếp (mã · tên · mức bằng chứng · cách app áp dụng):\n",
    );
    if input.methods.is_empty() {
        out.push_str("- (chưa có: sếp chưa có lượt học nào)\n");
    }
    for m in &input.methods {
        out.push_str(&format!(
            "- {} · {} · {} · {}\n",
            m.id, m.name, m.evidence, m.rule
        ));
    }
    if !input.can_propose_method {
        out.push_str("\nĐang có một đề xuất chờ sếp duyệt: không tạo proposal loại method.\n");
    }
    out.push_str(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
{\n\
  \"text\": \"lời đáp; số viết bằng mã {key}; được xuống dòng giữa các ý\",\n\
  \"blocks\": [\"mã khối\"],\n\
  \"evidence_keys\": [\"mã số liệu làm căn cứ ngoài các mã đã dùng trong text\"],\n\
  \"methods\": [\"mã phương pháp\"],\n\
  \"next\": \"một câu 10–160 ký tự: việc làm được ngay hoặc lựa chọn; hoặc null\",\n\
  \"proposal\": null | {\"type\": \"pace\", \"offer\": \"mã phương án\"} | {\"type\": \"method\", \"text\": \"cách học muốn thử, 20–200 ký tự\"},\n\
  \"insight\": null | {\"kind\": \"strength | weakness | habit | method | progress\", \"text\": \"20–220 ký tự, không chữ số\", \"evidence_keys\": [\"1–3 mã\"]},\n\
  \"external\": null | {\"item_ids\": [\"mã mục dạng [mã] trong ghi chú công cụ\"], \"note\": \"lời kể tóm tắt, 5–120 ký tự\"},\n\
  \"more_tools\": []\n\
}\n\
Sếp kể vừa học gì ở ngoài app (học cùng bạn, xem video, giáo trình): tìm mục bằng search_knowledge (vòng 1 chưa có thì xin ở more_tools), \
điền external với các mã mục đã thấy; nói rõ em ghi nhận là chưa kiểm chứng và sẽ hỏi thử ở các buổi sau. \
Không nói sếp đã biết, không tự rút gọn lộ trình. Không có mã mục khớp thì để external là null.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::chat_schema::Offer;
    use crate::ai::coach_schema::PaceFact;

    #[test]
    fn plan_prompt_lists_every_tool_and_the_follow_up_context() {
        let p = chat_plan(&PlanInput {
            turn_id: 2,
            question: "Áp dụng phương án đó đi".into(),
            topic: Some("Nhịp học".into()),
            history: vec![PastTurn {
                question: "25 phút thì sao?".into(),
                intent: Some("Sếp muốn so sánh nhịp 25 phút.".into()),
                answer: Some("Em đã so sánh.".into()),
                offers: vec![Offer {
                    id: "pace_25".into(),
                    kind: "pace".into(),
                    label: "25 phút mỗi ngày".into(),
                    minutes: Some(25),
                    feasible: true,
                }],
            }],
            screen: None,
            has_goal: true,
        });
        for (name, _) in READ_TOOLS {
            assert!(p.contains(name), "{name}");
        }
        assert!(p.contains("pace_25 = 25 phút mỗi ngày"));
        assert!(p.contains("Áp dụng phương án đó đi"));
    }

    #[test]
    fn answer_prompt_shows_facts_as_codes_and_the_length_of_its_kind() {
        let p = chat_answer(&AnswerInput {
            turn_id: 1,
            question: "q".into(),
            intent: "i".into(),
            kind: "teach".into(),
            round: 2,
            screen: None,
            history: vec![],
            facts: vec![PaceFact {
                key: "plan_due".into(),
                label: "Thẻ đến hạn".into(),
                value: "42 thẻ".into(),
            }],
            notes: vec!["に chỉ thời điểm".into()],
            blocks: vec![],
            offers: vec![],
            methods: vec![],
            can_propose_method: true,
            signal: None,
            current_minutes: None,
        });
        assert!(p.contains("{plan_due} Thẻ đến hạn: 42 thẻ"));
        assert!(p.contains("30–260 từ"));
        assert!(p.contains("に chỉ thời điểm"));
        // Vòng 2 không còn được xin thêm công cụ.
        assert!(!p.contains("xin thêm công cụ MỘT lần"));
    }
}
