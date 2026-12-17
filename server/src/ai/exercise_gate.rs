//! Content Quality Gate, phần luật thêm ngày 16/12/2026 từ lần học thử và rà bài đang dùng: câu tiếng
//! Nhật không tự nhiên hoặc có hai đáp án cùng đúng mà các luật cặp trợ từ của [`super::knowledge_check`]
//! chưa nhận ra, và bài luyện không hỏi đúng mẫu đang học. Chạy cùng chỗ với `ambiguous_exercise`: lúc
//! lưu bài mới và lúc rà lại bài đã lưu.

use crate::content::exercise::{Intent, Payload, BLANK};

/// Từ chỉ thời gian tính theo lúc nói hoặc lặp lại: dùng trực tiếp, không kèm に (毎朝ごはんを食べます).
const BARE_TIME: &[&str] = &[
    "毎朝",
    "毎日",
    "毎晩",
    "毎週",
    "毎月",
    "毎年",
    "まいあさ",
    "まいにち",
    "まいばん",
    "昨日",
    "きのう",
    "今日",
    "きょう",
    "明日",
    "あした",
    "あさって",
    "おととい",
    "今朝",
    "けさ",
    "今晩",
    "今週",
    "先週",
    "来週",
    "今月",
    "先月",
    "来月",
    "今年",
    "去年",
    "来年",
    "朝",
];

/// Chữ ngay sau に mà khi đó に đi với từ khác, không phải に chỉ thời điểm (朝になる, 毎日に感謝する,
/// 明日に備える, 今日にしましょう, 昨日に比べて…).
const NI_OTHER: &str = "なしすはもよつ対関比続限入備基応加反際至わか合向間延変弱強感近";

/// Từ chỉ thời gian đứng ngay trước に trong `text` mà đáng lẽ không có に.
fn bare_time_with_ni(text: &str) -> Option<&'static str> {
    BARE_TIME.iter().copied().find(|w| {
        text.match_indices(w).any(|(i, _)| {
            let Some(after) = text[i + w.len()..].strip_prefix('に') else {
                return false;
            };
            // 翌朝に, 次の朝に: buổi sáng cụ thể, に dùng được.
            let before = text[..i].chars().last();
            let specific = *w == "朝" && before.is_some_and(|c| c == '翌' || c == 'の');
            let next = after.chars().find(|c| !c.is_whitespace());
            !specific && next.is_some_and(|c| !NI_OTHER.contains(c))
        })
    })
}

fn number_word(s: &str) -> bool {
    let t = s.trim();
    let digit =
        |c: char| c.is_ascii_digit() || "０１２３４５６７８９一二三四五六七八九十百何".contains(c);
    t.chars().next().is_some_and(digit)
        && t.chars()
            .all(|c| digit(c) || "回度個本枚人冊台杯匹つ".contains(c))
}

fn japanese(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'))
}

/// Phản hồi viết bằng tiếng Nhật thay vì tiếng Việt: chữ Nhật ngoài phần trích dẫn nhiều hơn chữ Latin.
fn feedback_not_vietnamese(text: &str) -> bool {
    let (mut quoted, mut ja, mut latin) = (false, 0usize, 0usize);
    for c in text.chars() {
        match c {
            '「' | '“' => quoted = true,
            '」' | '”' => quoted = false,
            _ if quoted => {}
            '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' => ja += 1,
            _ if c.is_alphabetic() => latin += 1,
            _ => {}
        }
    }
    ja > 5 && ja > latin
}

/// Câu đầy đủ của bài khi điền đáp án mẫu (các câu học viên sẽ đọc như câu đúng).
fn full_sentences(p: &Payload) -> Vec<String> {
    match p {
        Payload::Choice(c) => vec![c.stem.replace(BLANK, c.correct.trim())],
        Payload::Cloze(c) => c
            .answers
            .first()
            .map(|a| c.stem.replace(BLANK, a.trim()))
            .into_iter()
            .collect(),
        Payload::Matching(m) => m
            .pairs
            .iter()
            .flat_map(|x| [x.left.clone(), x.right.clone()])
            .collect(),
        Payload::Ordering(o) => vec![o.sentence.clone()],
        Payload::Correction(c) => {
            let mut pieces = c.pieces.clone();
            if let (Some(slot), Some(a)) = (pieces.get_mut(c.wrong_index), c.answers.first()) {
                *slot = a.clone();
            }
            vec![pieces.concat()]
        }
        _ => Vec::new(),
    }
}

/// Đề, đáp án mẫu và mọi đáp án được nhận của bài chọn hay điền.
fn blank_parts(p: &Payload) -> Option<(&str, &str)> {
    match p {
        Payload::Choice(c) => Some((&c.stem, c.correct.trim())),
        Payload::Cloze(c) => Some((&c.stem, c.answers.first()?.trim())),
        _ => None,
    }
}

const HABIT: &[&str] = &[
    "毎朝",
    "毎日",
    "毎晩",
    "毎週",
    "いつも",
    "まいあさ",
    "まいにち",
];
const PAST: &[&str] = &[
    "昨日",
    "きのう",
    "去年",
    "先週",
    "先月",
    "昔",
    "むかし",
    "前",
    "まえ",
    "とき",
    "時",
    "ころ",
    "頃",
    "ごろ",
    "夏",
    "冬",
    "まで",
];

/// Câu sai hoặc không tự nhiên, hoặc có hai đáp án cùng đúng. Trả lời giải thích, `None` khi qua.
pub fn flaw(p: &Payload) -> Option<String> {
    for s in full_sentences(p) {
        if let Some(w) = bare_time_with_ni(&s) {
            return Some(format!(
                "câu “{s}” dùng に sau {w}: từ chỉ thời gian này dùng trực tiếp, không kèm に"
            ));
        }
    }
    if feedback_not_vietnamese(p.feedback_vi()) {
        return Some(format!(
            "phản hồi “{}” viết bằng tiếng Nhật: feedback_vi phải là tiếng Việt",
            p.feedback_vi()
        ));
    }
    for s in full_sentences(p) {
        // がてら đi sau danh từ hoặc thân ます (訪ねがてら), không đi sau thể từ điển.
        let plain = s.split("がてら").next().is_some_and(|b| {
            s.contains("がてら")
                && b.trim_end()
                    .ends_with(['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る'])
        });
        if plain {
            return Some(format!(
                "câu “{s}” dùng がてら sau thể từ điển: phải là danh từ hoặc thân ます (訪ねがてら)"
            ));
        }
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        // はし trơn vừa là cầu vừa là đũa; qua cầu nói 橋を渡る, không phải はしで行く (đọc ra «đi bằng đũa»).
        let bridge = ["はしで", "橋で"].iter().any(|w| s.contains(w))
            && (super::knowledge_check::has_motion_verb(&s)
                || ["渡り", "渡る", "渡っ", "わたり", "わたる", "わたっ"]
                    .iter()
                    .any(|w| s.contains(w)));
        if bridge {
            return Some(format!(
                "câu “{s}” không tự nhiên: qua cầu nói 橋を渡ります, còn はしで thường hiểu là bằng đũa; \
                 chọn phương tiện thật (電車, バス, 自転車)"
            ));
        }
    }
    if let Payload::Matching(m) = p {
        let loose = m
            .pairs
            .iter()
            .filter(|x| japanese(&x.left) && number_word(&x.right))
            .count();
        // Hai vế là hai nửa câu (犬の散歩がてら、 / 切手を買った。): nửa nào ghép với nửa nào cũng ra câu đúng.
        let halves = m
            .pairs
            .iter()
            .filter(|x| x.left.trim_end().ends_with('、') && japanese(&x.right))
            .count();
        if halves >= 2 {
            return Some(
                "bài ghép cặp nối hai nửa câu tiếng Nhật: ghép kiểu nào cũng ra câu đúng, không có một đáp án"
                    .into(),
            );
        }
        if loose >= 2 {
            return Some(
                "bài ghép cặp có vế phải chỉ là số lần hay số lượng: ghép kiểu nào cũng đúng, không có một \
                 đáp án"
                    .into(),
            );
        }
    }
    if let Payload::Correction(c) = p {
        let wrong = c.pieces.get(c.wrong_index)?.trim_end();
        let rest = c.pieces.concat();
        if let Some(time) = wrong.strip_suffix('に') {
            let timed = super::knowledge_check::after_time_word(time);
            let to_from = c.answers.iter().any(|a| a.trim() == format!("{time}から"));
            if timed && to_from && !rest.contains("まで") {
                return Some(format!(
                    "câu “{rest}” không thật sự sai: {time}に (lúc) và {time}から (từ lúc) đều đúng"
                ));
            }
        }
        // Đổi trong nhóm này chỉ đổi ý (đi tới, đi từ; liệt kê đủ, liệt kê vài thứ), câu gốc vẫn đúng.
        const DIRECTION: &[&str] = &["に", "へ", "から", "まで"];
        const LISTING: &[&str] = &["と", "や"];
        let same = |list: &[&str], x: &str, y: &str| list.contains(&x) && list.contains(&y);
        for a in &c.answers {
            let (x, y) = super::knowledge_check::differing_core(wrong, a.trim_end());
            // Chỉ thay danh từ, trợ từ giữ nguyên (コーヒーの方が → お茶の方が): không phải lỗi ngữ pháp.
            let noun = |s: &str| {
                s.chars()
                    .any(|c| matches!(c, '\u{30a1}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'))
            };
            if noun(x) && noun(y) && wrong.ends_with(['は', 'が', 'を', 'に', 'で', 'へ']) {
                return Some(format!(
                    "câu “{rest}” không sai ngữ pháp: cách sửa chỉ thay {x} bằng {y}"
                ));
            }
            if same(LISTING, x, y)
                || (same(DIRECTION, x, y) && super::knowledge_check::has_motion_verb(&rest))
            {
                return Some(format!(
                    "câu “{rest}” không thật sự sai: đổi {x} thành {y} chỉ đổi ý, cả hai đều đúng ngữ pháp"
                ));
            }
        }
        return None;
    }
    let (stem, answer) = blank_parts(p)?;
    let (before, after) = stem.split_once(BLANK)?;
    let before = before.trim_end();
    if matches!(answer, "は" | "が" | "を")
        && ["たしも", "私も", "さんも", "くんも", "ちゃんも", "生も"]
            .iter()
            .any(|w| before.ends_with(w))
    {
        return Some(format!(
            "câu “{stem}” điền {answer} ngay sau も là sai: も thay chỗ của は, が, を"
        ));
    }
    // Thiếu danh từ trước chỗ trống (駅まで＿＿行きます với đáp án で: câu quên mất バス).
    let dangling = (before.ends_with("まで") && matches!(answer, "で" | "を" | "へ" | "と"))
        || (before.ends_with('を') && PARTICLES.contains(&answer));
    if dangling {
        return Some(format!(
            "câu “{stem}” điền {answer} ngay sau một trợ từ khác: thiếu danh từ trước chỗ trống"
        ));
    }
    // 病院に行きます và 病院へ行きます đều đúng; bài chọn đáp án thì không có へ trong phương án nên không sao.
    if let Payload::Cloze(c) = p {
        let bare_motion = [
            "行き",
            "行く",
            "行っ",
            "来ます",
            "帰り",
            "帰る",
            "いきます",
            "かえり",
        ]
        .iter()
        .any(|v| after.trim_start().starts_with(v));
        if matches!(answer, "に" | "へ")
            && bare_motion
            && !(c.answers.iter().any(|a| a.trim() == "に")
                && c.answers.iter().any(|a| a.trim() == "へ"))
        {
            return Some(format!(
                "câu “{stem}” nhận cả に lẫn へ: ghi đủ hai đáp án trong answers"
            ));
        }
    }
    if answer == "に" && before.ends_with('回') {
        return Some(format!(
            "câu “{stem}” điền に sau số lần là sai: số lần đi thẳng với động từ (一日に二回飲みます)"
        ));
    }
    if matches!(answer, "の方が" | "のほうが" | "方が" | "ほうが")
        && before.contains('は')
        && !stem.contains("より")
    {
        return Some(format!(
            "câu “{stem}” dạng AはB＿＿… phải điền より, không phải {answer}"
        ));
    }
    if answer.ends_with('た')
        && HABIT.iter().any(|w| stem.contains(w))
        && !PAST.iter().any(|w| stem.contains(w))
    {
        return Some(format!(
            "câu “{stem}” nói thói quen hằng ngày mà đáp án ở quá khứ, không có mốc quá khứ: thêm mốc \
             (きのう, 去年) hoặc bỏ từ chỉ thói quen"
        ));
    }
    match p {
        Payload::Choice(c) => {
            let has = |list: &[&str]| c.distractors.iter().any(|d| list.contains(&d.trim()));
            if answer == "や" && has(&["と"]) && !after.contains("など") {
                return Some(format!(
                    "câu “{stem}” nhận cả や lẫn と: bỏ と khỏi phương án nhiễu hoặc thêm など"
                ));
            }
            // Câu chưa có chủ ngữ mà phương án nhiễu là は hay が: danh từ trước chỗ trống thành chủ ngữ và câu
            // vẫn đúng (兄は釣りに行きます, 先生は本をあげます). Gợi ý tiếng Việt không hiện lúc hỏi nên không
            // gỡ được chỗ mơ hồ này.
            let rest = stem.replace(BLANK, "");
            if matches!(answer, "と" | "に")
                && has(&["は", "が"])
                && !rest.contains(['は', 'が'])
                && !super::knowledge_check::has_context(stem)
                && !after.contains('回')
                && !super::knowledge_check::after_time_word(stem)
            {
                return Some(format!(
                    "câu “{stem}” chưa có chủ ngữ nên は hay が cũng ra câu đúng: thêm ngữ cảnh, chủ ngữ (わたしは…) \
                     hoặc đổi phương án nhiễu"
                ));
            }
            // へは, には, では: trợ từ ghép với は hay も vẫn đúng ngữ pháp (学校へは行きます).
            let compound = c.distractors.iter().map(|d| d.trim()).find(|d| {
                d.strip_suffix(['は', 'も']).is_some_and(|base| {
                    base == answer
                        || (matches!(base, "に" | "へ")
                            && matches!(answer, "に" | "へ")
                            && super::knowledge_check::takes_direction(stem))
                })
            });
            if let Some(d) = compound {
                return Some(format!(
                    "câu “{stem}” coi “{d}” là sai nhưng {d} cũng đúng ngữ pháp (thêm sắc thái chủ đề): đổi \
                     phương án nhiễu"
                ));
            }
            let per = ["一日", "一週間", "一か月", "一ヶ月", "一年"];
            if answer == "に"
                && has(&["で"])
                && after.contains('回')
                && per.iter().any(|w| before.ends_with(w))
            {
                return Some(format!(
                    "câu “{stem}” nhận cả に (mỗi) lẫn で (trong vòng): bỏ で khỏi phương án nhiễu"
                ));
            }
            let from_at = (answer == "から" && has(&["に"])) || (answer == "に" && has(&["から"]));
            if from_at && super::knowledge_check::after_time_word(stem) && !after.contains("まで")
            {
                return Some(format!(
                    "câu “{stem}” nhận cả に (lúc) lẫn から (từ lúc): thêm まで hoặc đổi phương án nhiễu"
                ));
            }
            if matches!(answer, "の方が" | "のほうが" | "方が" | "ほうが")
                && after.contains("より")
                && has(&["は", "が"])
            {
                return Some(format!(
                    "câu “{stem}” cũng đúng với は (AはBより…): đổi phương án nhiễu"
                ));
            }
        }
        Payload::Cloze(c) => {
            if answer == "や"
                && !after.contains("など")
                && !c.answers.iter().any(|a| a.trim() == "と")
            {
                return Some(format!(
                    "câu điền “{stem}” chỉ nhận や nhưng と cũng đúng: ghi cả と vào answers hoặc thêm など"
                ));
            }
            let starts = |k: char| c.answers.iter().any(|a| a.trim().starts_with(k));
            if starts('速') && starts('早') {
                return Some(format!(
                    "câu điền “{stem}” nhận cả 速い (nhanh về tốc độ) lẫn 早い (sớm): hai từ khác nghĩa"
                ));
            }
        }
        _ => {}
    }
    None
}

/// Mẫu chỉ là một trợ từ: bài luyện phải hỏi đúng trợ từ đó.
const PARTICLES: &[&str] = &[
    "は", "が", "を", "に", "へ", "で", "と", "や", "も", "から", "まで", "より", "の", "だけ",
    "しか", "ので", "のに",
];

/// Nơi chốn hay đứng trước で chỉ địa điểm (台所で焼きます), không phải phương tiện.
const PLACES: &[&str] = &[
    "台所",
    "だいどころ",
    "公園",
    "こうえん",
    "学校",
    "がっこう",
    "図書館",
    "としょかん",
    "教室",
    "きょうしつ",
    "部屋",
    "へや",
    "家",
    "いえ",
    "うち",
    "駅",
    "えき",
    "会社",
    "かいしゃ",
    "店",
    "みせ",
    "病院",
    "びょういん",
    "レストラン",
    "スーパー",
    "デパート",
    "ホテル",
    "銀行",
    "ぎんこう",
    "庭",
    "にわ",
    "海",
    "うみ",
];

/// Mẫu trợ từ có nhiều nghĩa tách thành nhiều mẫu (で phương tiện, に nơi tồn tại): câu dùng đúng trợ từ mà
/// theo nghĩa khác thì dạy lẫn hai mẫu, có khi còn sai (公園に遊んでいます).
fn wrong_sense(pattern: &str, main: &str, p: &Payload) -> Option<String> {
    let sentences = || {
        full_sentences(p)
            .into_iter()
            .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .filter(|s| s.contains(main) && japanese(s))
    };
    if main == "に" && pattern.contains("existence") {
        return sentences()
            .find(|s| {
                ["ています", "でいます", "ている", "でいる"].iter().any(|v| s.contains(v))
                    || !["あり", "ある", "いま", "いる", "いた", "いない"].iter().any(|v| s.contains(v))
            })
            .map(|s| {
                format!(
                    "câu “{s}” không phải nơi tồn tại: mẫu này chỉ đi với あります/います (nơi làm việc gì dùng で)"
                )
            });
    }
    if main == "で" && pattern.contains("means") {
        return sentences()
            .find(|s| PLACES.iter().any(|w| s.contains(&format!("{w}で"))))
            .map(|s| {
                format!("câu “{s}” dùng で chỉ nơi chốn, không phải phương tiện hay công cụ")
            });
    }
    None
}

/// Bài luyện của một mẫu trợ từ (`〜や`, `〜に（frequency）`) mà chỗ trống lại hỏi từ khác (`あります`,
/// `二回`): làm đúng không cho biết sếp dùng được mẫu chưa. Bài chọn cách diễn đạt có ngữ cảnh thì không
/// xét (đáp án có thể là mẫu gần nghĩa).
pub fn off_target(pattern: &str, p: &Payload) -> Option<String> {
    let main = pattern
        .split(['（', '('])
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches(['〜', '～', '~']);
    if !PARTICLES.contains(&main) || p.assessment_intent() == Some(Intent::ExpressionChoice) {
        return None;
    }
    if let Some(why) = wrong_sense(pattern, main, p) {
        return Some(why);
    }
    if let Payload::Matching(m) = p {
        // Ghép がっこう với “đến trường”: không cặp nào có trợ từ thì chỉ là dịch từ. Bài ghép các mẫu gần
        // nghĩa (〜から, 〜ので) có mẫu đang học nên qua.
        let asks = m
            .pairs
            .iter()
            .any(|x| x.left.contains(main) || x.right.contains(main));
        return (!asks).then(|| {
            format!("bài ghép cặp của mẫu {main} không có cặp nào chứa {main}: làm đúng chỉ cần biết từ")
        });
    }
    let (stem, answer) = blank_parts(p)?;
    (answer != main).then(|| {
        format!("câu “{stem}” của mẫu {main} lại hỏi “{answer}”: chỗ trống phải là chính {main}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(v: serde_json::Value) -> Payload {
        serde_json::from_value(v).unwrap()
    }

    /// Bài soạn thêm chiều 16/12/2026: đúng trợ từ nhưng sai nghĩa của mẫu, và に/へ chỉ nhận một.
    #[test]
    fn blocks_the_right_particle_in_the_wrong_sense() {
        let place = "〜に（place of existence）";
        let play = choice(
            "こうえん＿＿ おとこのこが あそんでいます。",
            "に",
            ["を", "へ", "と"],
        );
        assert!(off_target(place, &play).unwrap().contains("nơi tồn tại"));
        let cat = choice(
            "つくえの した＿＿ ねこが います。",
            "に",
            ["を", "へ", "と"],
        );
        assert_eq!(off_target(place, &cat), None);
        let order = |s: &str, a: &str, b: &str| {
            p(
                json!({"type": "ordering", "sentence": s, "pieces": [a, b], "alt_orders": [],
                     "hint_vi": "g", "feedback_vi": ""}),
            )
        };
        let means = "〜で（means）";
        let kitchen = order("台所で魚を焼きます。", "台所で", "魚を焼きます。");
        assert!(off_target(means, &kitchen).unwrap().contains("nơi chốn"));
        let chopsticks = order("はしでご飯を食べます。", "はしで", "ご飯を食べます。");
        assert_eq!(off_target(means, &chopsticks), None);
        let go = |answers: &[&str]| {
            p(
                json!({"type": "cloze", "stem": "父は病院＿＿行きます。", "hint_vi": "g",
                     "answers": answers, "readings": []}),
            )
        };
        assert!(flaw(&go(&["に"])).unwrap().contains("に lẫn へ"));
        assert_eq!(flaw(&go(&["に", "へ"])), None);
    }

    /// Các bài AI soạn thật ngày 16/12/2026 còn lọt qua cổng.
    #[test]
    fn blocks_missing_nouns_japanese_feedback_and_open_pairs() {
        let why = |q: &Payload| flaw(q).unwrap_or_default();
        let bus = choice("駅まで＿＿行きます。", "で", ["に", "を", "と"]);
        assert!(why(&bus).contains("thiếu danh từ"));
        assert_eq!(
            flaw(&choice(
                "駅までバス＿＿行きます。",
                "で",
                ["に", "を", "と"]
            )),
            None
        );
        let brother = choice("週末、兄＿＿釣りに行きます。", "と", ["は", "を", "に"]);
        assert!(why(&brother).contains("chưa có chủ ngữ"));
        let topic = choice(
            "わたしは週末、兄＿＿釣りに行きます。",
            "と",
            ["は", "を", "に"],
        );
        assert_eq!(flaw(&topic), None);
        let cloze = |stem: &str, answer: &str, feedback: &str| {
            p(
                json!({"type": "cloze", "stem": stem, "hint_vi": "g", "answers": [answer],
                     "readings": [], "feedback_vi": feedback}),
            )
        };
        let ja = cloze(
            "妹は犬＿＿公園を走ります。",
            "と",
            "「犬」と一緒に走る相手を表すため「と」が入ります。",
        );
        assert!(why(&ja).contains("tiếng Việt"));
        let vi = cloze(
            "妹は犬＿＿公園を走ります。",
            "と",
            "犬 là bạn đồng hành nên dùng と, không dùng に.",
        );
        assert_eq!(flaw(&vi), None);
        assert!(why(&cloze("家を訪ねる＿＿、畑を見た。", "がてら", "")).contains("thể từ điển"));
        assert_eq!(flaw(&cloze("家を訪ね＿＿、畑を見た。", "がてら", "")), None);
        let halves = p(json!({"type": "matching", "hint_vi": "g", "pairs": [
            {"left": "郵便局へ行きがてら、", "right": "切手を買った。"},
            {"left": "犬の散歩がてら、", "right": "近所の人に会った。"},
            {"left": "町を歩きがてら、", "right": "新しい店を探した。"}]}));
        assert!(why(&halves).contains("hai nửa câu"));
    }

    #[test]
    fn blocks_the_bridge_sentence_compound_particles_and_bare_word_pairs() {
        // 〜で ngày 16/12/2026: «đi bằng cầu».
        let bridge = p(
            json!({"type": "cloze", "stem": "はし＿＿学校へ行きます。", "hint_vi": "g",
            "answers": ["で"], "readings": []}),
        );
        assert!(flaw(&bridge).unwrap().contains("橋を渡ります"));
        // はしで食べる (đũa) là câu thật, kể cả khi câu có わたし.
        let chopsticks = p(
            json!({"type": "cloze", "stem": "わたしは はし＿＿ごはんを食べます。", "hint_vi": "g",
            "answers": ["で"], "readings": []}),
        );
        assert_eq!(flaw(&chopsticks), None);
        // へは vẫn đúng ở chỗ của に chỉ đích đến; には ở chỗ của に cũng vậy.
        let q = choice(
            "わたしは がっこう＿＿行きます。",
            "に",
            ["を", "で", "へは"],
        );
        assert!(flaw(&q).unwrap().contains("へは"));
        assert_eq!(
            flaw(&choice("がっこう＿＿行きます。", "に", ["を", "で", "と"])),
            None
        );
        let pairs = |l: [&str; 3]| {
            p(json!({"type": "matching", "hint_vi": "g", "pairs": [
                {"left": l[0], "right": "đến trường"}, {"left": l[1], "right": "đến Nhật"},
                {"left": l[2], "right": "về nhà"}]}))
        };
        let bare = pairs(["がっこう", "日本", "うち"]);
        assert!(off_target("〜に（destination）", &bare).is_some());
        let full = pairs(["がっこうに", "日本に", "うちに"]);
        assert_eq!(off_target("〜に（destination）", &full), None);
        assert_eq!(off_target("〜がてら", &bare), None);
    }

    fn choice(stem: &str, correct: &str, distractors: [&str; 3]) -> Payload {
        p(
            json!({"type": "choice", "stem": stem, "hint_vi": "gợi ý", "correct": correct,
                 "distractors": distractors}),
        )
    }

    fn cloze(stem: &str, answers: &[&str]) -> Payload {
        p(json!({"type": "cloze", "stem": stem, "hint_vi": "gợi ý", "answers": answers}))
    }

    fn ordering(s: &str) -> Payload {
        p(json!({"type": "ordering", "hint_vi": "gợi ý", "sentence": s, "pieces": [s]}))
    }

    #[test]
    fn ni_after_a_relative_time_word_is_caught() {
        for bad in [
            "朝に ごはんを 食べます。",
            "毎日に日本語を勉強します。",
            "きのうに映画を見た。",
        ] {
            assert!(flaw(&ordering(bad)).is_some(), "{bad}");
        }
        for ok in [
            "毎朝ごはんを食べます。",
            "朝になりました。",
            "日曜日にテニスをします。",
            "今日は日本に行きます。",
            "明日に備えて早く寝ます。",
            "昨日に比べて寒いです。",
            "翌朝に出発した。",
            "来週に延期します。",
        ] {
            assert_eq!(flaw(&ordering(ok)), None, "{ok}");
        }
    }

    #[test]
    fn two_valid_answers_and_wrong_sentences_are_caught() {
        let at = choice(
            "わたしは 9時＿＿学校へ行きます。",
            "から",
            ["に", "を", "は"],
        );
        assert!(flaw(&at).is_some());
        let span = choice("9時＿＿5時まで働きます。", "から", ["に", "を", "は"]);
        assert_eq!(flaw(&span), None);
        let than = choice(
            "りんご＿＿バナナより好きです。",
            "の方が",
            ["は", "を", "に"],
        );
        assert!(flaw(&than).is_some());
        let fine = choice(
            "りんご＿＿バナナより好きです。",
            "の方が",
            ["を", "に", "で"],
        );
        assert_eq!(flaw(&fine), None);
        assert!(flaw(&cloze("電車はバスより＿＿です。", &["速い", "早い"])).is_some());
        assert_eq!(
            flaw(&cloze("電車はバスより＿＿です。", &["速い", "はやい"])),
            None
        );
        assert!(flaw(&cloze("毎朝、パンを＿＿。", &["食べた"])).is_some());
        assert_eq!(flaw(&cloze("去年は毎朝、パンを＿＿。", &["食べた"])), None);
        assert!(flaw(&cloze("わたしは学生です。わたしも＿＿学生です。", &["は"])).is_some());
        assert_eq!(flaw(&cloze("子ども＿＿います。", &["が", "は"])), None);
        let open = p(
            json!({"type": "correction", "hint_vi": "x", "pieces": ["店は", "10時に", "開きます。"],
                            "wrong_index": 1, "answers": ["10時から"]}),
        );
        assert!(flaw(&open).is_some());
        let many = p(json!({"type": "matching", "hint_vi": "x", "pairs": [
            {"left": "一日に", "right": "一回"}, {"left": "一週間に", "right": "三回"},
            {"left": "一か月に", "right": "二回"}]}));
        assert!(flaw(&many).is_some());
        let meaning = p(json!({"type": "matching", "hint_vi": "x", "pairs": [
            {"left": "ba lần", "right": "三回"}, {"left": "một lần", "right": "一回"}]}));
        assert_eq!(flaw(&meaning), None);
    }

    /// Các bài AI soạn lại ngày 16/12/2026 vẫn sai sau luật đầu tiên.
    #[test]
    fn rewritten_exercises_with_the_same_kind_of_flaw_are_caught() {
        let a = choice(
            "この本はあの本＿＿おもしろいです。",
            "の方が",
            ["を", "に", "へ"],
        );
        assert!(flaw(&a).is_some());
        let a = choice(
            "わたしは毎朝、パン＿＿たまごを食べます。",
            "や",
            ["と", "を", "に"],
        );
        assert!(flaw(&a).is_some());
        let a = choice("パン＿＿たまごなどを食べます。", "や", ["と", "を", "に"]);
        assert_eq!(flaw(&a), None);
        let a = choice("一週間＿＿三回、勉強します。", "に", ["は", "を", "で"]);
        assert!(flaw(&a).is_some());
        let fix = |pieces: [&str; 3], i: usize, a: &str| {
            p(
                json!({"type": "correction", "hint_vi": "x", "pieces": pieces, "wrong_index": i,
                     "answers": [a]}),
            )
        };
        assert!(flaw(&fix(
            ["わたしは", "本と雑誌", "を読みます。"],
            1,
            "本や雑誌"
        ))
        .is_some());
        assert!(flaw(&fix(
            ["コーヒーの方が", "お茶より", "好きです。"],
            0,
            "お茶の方が"
        ))
        .is_some());
        let a = choice(
            "父は一日に二回＿＿コーヒーを飲みます。",
            "に",
            ["は", "を", "へ"],
        );
        assert!(flaw(&a).is_some());
        assert_eq!(
            flaw(&fix(["母は", "台所に", "料理をします。"], 1, "台所で")),
            None
        );
        assert!(flaw(&fix(["学校へ", "帰ります", "から。"], 0, "学校から")).is_some());
        assert_eq!(
            flaw(&fix(
                ["月曜日を", "日本語を", "勉強します。"],
                0,
                "月曜日に"
            )),
            None
        );
        assert_eq!(
            flaw(&fix(
                ["鈴木さんに除いて、", "みんな", "来た。"],
                0,
                "鈴木さんを除いて、"
            )),
            None
        );
        assert_eq!(flaw(&fix(["学校", "を", "行きます。"], 1, "へ")), None);
    }

    #[test]
    fn particle_drills_must_ask_for_the_particle() {
        assert!(off_target("〜や", &cloze("本やノートが＿＿。", &["あります"])).is_some());
        assert!(off_target(
            "〜に（frequency）",
            &cloze("一日に＿＿飲みます。", &["二回"])
        )
        .is_some());
        assert_eq!(
            off_target("〜や", &cloze("本＿＿ノートがあります。", &["や"])),
            None
        );
        assert_eq!(
            off_target("〜た", &cloze("きのう、パンを＿＿。", &["食べた"])),
            None
        );
        let mut v = serde_json::to_value(choice(
            "「だれが学生ですか。」「妹＿＿学生です。」",
            "が",
            ["は", "を", "に"],
        ))
        .unwrap();
        v["assessment_intent"] = json!("expression_choice");
        assert_eq!(off_target("〜は", &p(v)), None);
    }
}
