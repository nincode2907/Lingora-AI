//! Tầng 2 của việc kiểm nội dung AI soạn: kiểm kiến thức (nhanxet 12/12/2026 mục 5).
//!
//! Tầng 1 (khuôn, độ dài, mã) nằm ở từng khuôn. Tầng này chỉ kiểm những lỗi có tính hệ thống mà code
//! tự kiểm được bằng quy tắc, không gọi thêm AI:
//!
//! - Bài giảng thể chia nền tảng (て, た, ない, khả năng, bị động) phải có bảng chia **đủ** theo
//!   checklist của chính thể đó (nhanxet 12/12/2026 vòng sau, mục 4): mỗi thể có quy tắc và ngoại lệ
//!   riêng (thể ない có ある → ない, thể bị động có う → われる, thể khả năng nhóm 2 thêm られる), nên
//!   không đếm số nhóm chung mà đối chiếu từng mục; từng dòng phải chia đúng quy tắc. Bảng đúng mà thiếu nhóm (bài 〜た chỉ có 書く, 飲む,
//!   行く, 見る, する, 来る) thì người mới học không tự chia được 買う, 泳ぐ, 話す.
//! - Câu hỏi chỉ cho chọn một đáp án thì phải có đúng một đáp án hợp lệ theo yêu cầu của đề. Ca code
//!   tự nhận ra: chỗ trống chỉ đích đến với động từ di chuyển nhận cả へ lẫn に (あした、京都＿＿行きます),
//!   nên không để trợ từ còn lại làm phương án nhiễu. へ và に cùng xuất hiện ở câu khác vẫn được.
//!
//! - Content Quality Gate, tầng ngữ nghĩa bằng code (nhanxet 14/12/2026 vòng sau, mục 4 và 7): bài
//!   chỉ nhận một đáp án thì đáp án còn lại phải sai thật. Ba nhóm hay bị soạn sai được code nhận ra:
//!   は↔が (khác trọng tâm thông tin, cả hai thường đúng ngữ pháp), に↔へ chỉ đích đến của động từ di
//!   chuyển hay người nhận của động từ gửi, から↔ので chỉ nguyên nhân. Bài sửa câu sai mà chỗ sai chỉ là đổi trong một nhóm như vậy thì
//!   câu gốc không thật sự sai; câu chọn hay câu điền は/が mà đề không có ngữ cảnh (câu hỏi, hội thoại)
//!   thì không bắt được một đáp án duy nhất. Một luật chung theo nhóm, không thêm luật cấm riêng cho
//!   từng câu. [`ambiguous_exercise`] chạy khi lưu bài mới và khi rà lại bài đã lưu ([`sweep_stored`]).
//!
//! Tầng 3 (dễ hiểu, ví dụ tự nhiên) kiểm bằng mắt trên tập mẫu, không nằm ở đây.

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::Connection;

use crate::content::exercise::{self, Payload};

/// Thể chia nền tảng cần bảng chia đủ nhóm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Te,
    Ta,
    Nai,
    Potential,
    Passive,
}

impl Form {
    pub fn name_vi(self) -> &'static str {
        match self {
            Form::Te => "thể て",
            Form::Ta => "thể た",
            Form::Nai => "thể ない",
            Form::Potential => "thể khả năng",
            Form::Passive => "thể bị động",
        }
    }

    /// Checklist bảng chia của thể này: các mục phải có, theo thứ tự hiện trong lời nhắc. Mỗi thể một
    /// danh sách riêng, gồm cả ngoại lệ của thể đó.
    pub fn required(self) -> &'static [Family] {
        use Family::*;
        match self {
            Form::Te | Form::Ta => &[UTsuRu, MuBuNu, Ku, Gu, Su, Iku, Ichidan, Suru, Kuru],
            Form::Nai => &[Godan, GodanU, Aru, Ichidan, Suru, Kuru],
            Form::Potential => &[Godan, Ichidan, Suru, Kuru],
            Form::Passive => &[Godan, GodanU, Ichidan, Suru, Kuru],
        }
    }

    /// Điều bài giảng thể này phải nói ngoài bảng chia (lời nhắc nêu, code không kiểm được bằng quy tắc).
    pub fn teaching_notes(self) -> &'static str {
        match self {
            Form::Te | Form::Ta => "",
            Form::Nai => "Nói rõ ある là ngoại lệ (ある → ない, không có あらない).",
            Form::Potential => {
                "Nói rõ tân ngữ thường đổi を thành が (日本語が話せる); 食べれる (bỏ ら) chỉ là văn nói,                  bảng ghi dạng chuẩn 食べられる; ある và わかる không có thể khả năng."
            }
            Form::Passive => {
                "Nói rõ người làm hành động đánh dấu bằng に (先生に叱られる); nhóm 2 và 来る ở thể bị động                  trùng hình với thể khả năng, phân biệt bằng ngữ cảnh."
            }
        }
    }
}

/// Nhóm động từ trong bảng chia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Nhóm 1 đuôi う・つ・る (thể て/た: った・って).
    UTsuRu,
    /// Nhóm 1 đuôi む・ぶ・ぬ (んだ・んで).
    MuBuNu,
    Ku,
    Gu,
    Su,
    /// 行く: ngoại lệ của đuôi く ở thể て/た.
    Iku,
    /// Nhóm 1 bất kỳ (thể ない, khả năng, bị động).
    Godan,
    /// Nhóm 1 đuôi う ở thể ない và bị động (う → わ, không phải あ).
    GodanU,
    /// ある ở thể ない: ngoại lệ (ある → ない).
    Aru,
    Ichidan,
    Suru,
    Kuru,
}

impl Family {
    /// Mục checklist của nhóm này ở thể `form`: quy tắc kèm ví dụ, vì cùng một nhóm mà mỗi thể chia
    /// khác (nhóm 2: た thì bỏ る thêm た, khả năng thì bỏ る thêm られる).
    pub fn label(self, form: Form) -> &'static str {
        use Family::*;
        match (self, form) {
            (UTsuRu, Form::Te) => "nhóm 1 đuôi う・つ・る → って (買う → 買って)",
            (UTsuRu, _) => "nhóm 1 đuôi う・つ・る → った (買う → 買った)",
            (MuBuNu, Form::Te) => "nhóm 1 đuôi む・ぶ・ぬ → んで (飲む → 飲んで)",
            (MuBuNu, _) => "nhóm 1 đuôi む・ぶ・ぬ → んだ (飲む → 飲んだ)",
            (Ku, Form::Te) => "nhóm 1 đuôi く → いて (書く → 書いて)",
            (Ku, _) => "nhóm 1 đuôi く → いた (書く → 書いた)",
            (Gu, Form::Te) => "nhóm 1 đuôi ぐ → いで (泳ぐ → 泳いで)",
            (Gu, _) => "nhóm 1 đuôi ぐ → いだ (泳ぐ → 泳いだ)",
            (Su, Form::Te) => "nhóm 1 đuôi す → して (話す → 話して)",
            (Su, _) => "nhóm 1 đuôi す → した (話す → 話した)",
            (Iku, Form::Te) => "ngoại lệ 行く → 行って",
            (Iku, _) => "ngoại lệ 行く → 行った",
            (Godan, Form::Nai) => "nhóm 1: đuôi u → a + ない (書く → 書かない)",
            (Godan, Form::Potential) => "nhóm 1: đuôi u → e + る (書く → 書ける)",
            (Godan, Form::Passive) => "nhóm 1: đuôi u → a + れる (書く → 書かれる)",
            (Godan, _) => "nhóm 1 (書く)",
            (GodanU, Form::Passive) => {
                "nhóm 1 đuôi う → われる, không phải あれる (買う → 買われる)"
            }
            (GodanU, _) => "nhóm 1 đuôi う → わない, không phải あない (買う → 買わない)",
            (Aru, _) => "ngoại lệ ある → ない",
            (Ichidan, Form::Te) => "nhóm 2: bỏ る + て (食べる → 食べて)",
            (Ichidan, Form::Ta) => "nhóm 2: bỏ る + た (食べる → 食べた)",
            (Ichidan, Form::Nai) => "nhóm 2: bỏ る + ない (食べる → 食べない)",
            (Ichidan, _) => "nhóm 2: bỏ る + られる (食べる → 食べられる)",
            (Suru, Form::Te) => "する → して",
            (Suru, Form::Ta) => "する → した",
            (Suru, Form::Nai) => "する → しない",
            (Suru, Form::Potential) => "する → できる (勉強する → 勉強できる)",
            (Suru, Form::Passive) => "する → される",
            (Kuru, Form::Te) => "来る → 来て (きて)",
            (Kuru, Form::Ta) => "来る → 来た (きた)",
            (Kuru, Form::Nai) => "来る → 来ない (こない)",
            (Kuru, _) => "来る → 来られる (こられる)",
        }
    }
}

/// Mẫu là thể chia nền tảng nào (theo khoá mẫu trong kho: “〜た”, “〜て”, “〜ない”, “〜える / 〜られる
/// （potential）”, “〜れる / 〜られる（passive）”). Mẫu dùng thể chia vào việc khác (“〜て（reason）”,
/// “〜てください”) không tính: bài đó dạy cách dùng, không dạy cách chia.
pub fn fundamental_form(pattern: &str) -> Option<Form> {
    let lower = pattern.to_lowercase();
    if lower.contains("potential") {
        return Some(Form::Potential);
    }
    if lower.contains("passive") {
        return Some(Form::Passive);
    }
    let main: String = pattern
        .trim()
        .trim_start_matches(['〜', '～', '~'])
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    match main.as_str() {
        "て" | "て形" | "で" => Some(Form::Te),
        "た" | "た形" | "だ形" => Some(Form::Ta),
        "ない" | "ない形" => Some(Form::Nai),
        _ => None,
    }
}

fn a_row(c: char) -> Option<char> {
    Some(match c {
        'う' => 'わ',
        'く' => 'か',
        'ぐ' => 'が',
        'す' => 'さ',
        'つ' => 'た',
        'ぬ' => 'な',
        'ぶ' => 'ば',
        'む' => 'ま',
        'る' => 'ら',
        _ => return None,
    })
}

fn e_row(c: char) -> Option<char> {
    Some(match c {
        'う' => 'え',
        'く' => 'け',
        'ぐ' => 'げ',
        'す' => 'せ',
        'つ' => 'て',
        'ぬ' => 'ね',
        'ぶ' => 'べ',
        'む' => 'め',
        'る' => 'れ',
        _ => return None,
    })
}

/// Các cách chia đúng của một động từ ở thể `form`, mỗi cách kèm nhóm. Động từ đuôi る có hai khả năng
/// (nhóm 1 hay nhóm 2): code không có từ điển chia nên nhận cả hai. Rỗng khi không nhận ra động từ.
pub fn conjugations(base: &str, form: Form) -> Vec<(String, Family)> {
    let base = base.trim();
    let mut out = Vec::new();
    // 来る / くる và する (kể cả 勉強する) trước: không theo đuôi.
    for (dict, ki, ko) in [("来る", "来", "来"), ("くる", "き", "こ")] {
        if let Some(stem) = base.strip_suffix(dict) {
            let f = match form {
                Form::Te => format!("{stem}{ki}て"),
                Form::Ta => format!("{stem}{ki}た"),
                Form::Nai => format!("{stem}{ko}ない"),
                Form::Potential | Form::Passive => format!("{stem}{ko}られる"),
            };
            return vec![(f, Family::Kuru)];
        }
    }
    if let Some(stem) = base.strip_suffix("する") {
        let f = match form {
            Form::Te => format!("{stem}して"),
            Form::Ta => format!("{stem}した"),
            Form::Nai => format!("{stem}しない"),
            Form::Potential => format!("{stem}できる"),
            Form::Passive => format!("{stem}される"),
        };
        return vec![(f, Family::Suru)];
    }
    let Some(last) = base.chars().last() else {
        return out;
    };
    let stem = &base[..base.len() - last.len_utf8()];
    // Nhóm 2: đuôi る (từ điển chia cần để biết chắc; ở đây nhận cả hai).
    if last == 'る' {
        let f = match form {
            Form::Te => format!("{stem}て"),
            Form::Ta => format!("{stem}た"),
            Form::Nai => format!("{stem}ない"),
            Form::Potential | Form::Passive => format!("{stem}られる"),
        };
        out.push((f, Family::Ichidan));
    }
    let iku = matches!(base, "行く" | "いく") || base.ends_with("行く");
    match form {
        Form::Te | Form::Ta => {
            let (t, d) = if form == Form::Te {
                ("て", "で")
            } else {
                ("た", "だ")
            };
            let (tail, fam) = match last {
                'う' | 'つ' | 'る' => (format!("っ{t}"), Family::UTsuRu),
                'む' | 'ぶ' | 'ぬ' => (format!("ん{d}"), Family::MuBuNu),
                'く' if iku => (format!("っ{t}"), Family::Iku),
                'く' => (format!("い{t}"), Family::Ku),
                'ぐ' => (format!("い{d}"), Family::Gu),
                'す' => (format!("し{t}"), Family::Su),
                _ => return out,
            };
            out.push((format!("{stem}{tail}"), fam));
        }
        Form::Nai => {
            if base == "ある" {
                out.push(("ない".to_string(), Family::Aru));
            } else if let Some(a) = a_row(last) {
                let fam = if last == 'う' {
                    Family::GodanU
                } else {
                    Family::Godan
                };
                out.push((format!("{stem}{a}ない"), fam));
            }
        }
        Form::Potential => {
            if let Some(e) = e_row(last) {
                out.push((format!("{stem}{e}る"), Family::Godan));
            }
        }
        Form::Passive => {
            if let Some(a) = a_row(last) {
                let fam = if last == 'う' {
                    Family::GodanU
                } else {
                    Family::Godan
                };
                out.push((format!("{stem}{a}れる"), fam));
            }
        }
    }
    out
}

/// Nhóm mà một dòng đã chia thuộc về (khi chia đúng); `Err` nói rõ dòng sai.
pub fn row_family(base: &str, form_text: &str, form: Form) -> Result<Family, String> {
    let all = conjugations(base, form);
    if all.is_empty() {
        return Err(format!("“{base}” không phải động từ thể từ điển"));
    }
    let given: String = form_text.chars().filter(|c| !c.is_whitespace()).collect();
    all.iter()
        .find(|(f, _)| *f == given)
        .map(|(_, fam)| *fam)
        .ok_or_else(|| {
            let want: Vec<&str> = all.iter().map(|(f, _)| f.as_str()).collect();
            format!(
                "{base} → {form_text} chia sai {} (đúng là {})",
                form.name_vi(),
                want.join(" hoặc ")
            )
        })
}

/// Kiểm bảng chia của bài giảng thể `form`: từng dòng chia đúng, và có đủ các nhóm bắt buộc. Dòng
/// `(động từ thể từ điển, dạng đã chia)`.
pub fn check_table(form: Form, rows: &[(&str, &str)]) -> Result<(), String> {
    if rows.is_empty() {
        return Err(format!(
            "bài {} cần khối conjugation có đủ: {}",
            form.name_vi(),
            labels(form, form.required())
        ));
    }
    let mut seen = Vec::new();
    for (base, f) in rows {
        let fam = row_family(base, f, form)?;
        seen.push(fam);
        // Nhóm 1 cụ thể cũng là “nhóm 1” (thể ない, khả năng, bị động gom chung).
        if matches!(
            fam,
            Family::UTsuRu | Family::MuBuNu | Family::Ku | Family::Gu | Family::Su | Family::GodanU
        ) {
            seen.push(Family::Godan);
        }
    }
    let missing: Vec<Family> = form
        .required()
        .iter()
        .copied()
        .filter(|f| !seen.contains(f))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "bảng chia {} còn thiếu: {} (người mới học cần đủ quy tắc để tự chia)",
            form.name_vi(),
            labels(form, &missing)
        ))
    }
}

fn labels(form: Form, list: &[Family]) -> String {
    list.iter()
        .map(|f| f.label(form))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Dòng nhắc thêm vào lời nhắc soạn bài giảng của thể chia nền tảng.
pub fn table_instruction(form: Form) -> String {
    let mut out = format!(
        "Mẫu này là {}: bắt buộc có khối conjugation, mỗi mục sau ít nhất một dòng, chia đúng quy tắc: {}. \
         Mỗi dòng ghi động từ thể từ điển ở base và dạng đã chia ở form.",
        form.name_vi(),
        labels(form, form.required())
    );
    let notes = form.teaching_notes();
    if !notes.is_empty() {
        out.push(' ');
        out.push_str(notes);
    }
    out
}

/// Động từ di chuyển (gốc chữ Hán hay kana) mà chỗ chỉ đích đến nhận cả へ lẫn に.
const MOTION: &[&str] = &[
    "行き",
    "行く",
    "行っ",
    "行か",
    "いき",
    "いく",
    "いっ",
    "来ま",
    "来る",
    "来た",
    "来て",
    "へきま",
    "にきま",
    "へきた",
    "にきた",
    "くる",
    "帰",
    "かえり",
    "かえる",
    "かえっ",
    "戻",
    "もど",
    "向か",
    "むか",
    "出かけ",
    "でかけ",
    "引っ越",
    "ひっこ",
    "着き",
    "着く",
    "着い",
    "つきます",
    "通",
    "かよ",
    "上京",
    "旅行",
];

/// Câu có động từ di chuyển (đi, đến, về…) không.
pub fn has_motion_verb(text: &str) -> bool {
    MOTION.iter().any(|m| text.contains(m))
}

/// Động từ gửi, viết cho ai (送る, 出す, 届ける, 手紙を書く): người nhận đánh dấu được bằng cả に lẫn へ.
const SENDING: &[&str] = &[
    "送",
    "おくり",
    "おくる",
    "おくっ",
    "出しま",
    "出す",
    "出した",
    "届け",
    "とどけ",
    "手紙を書",
    "てがみを書",
    "てがみをか",
];

/// Chỗ trước động từ nhận cả に lẫn へ: đích đến của động từ di chuyển, hay người nhận của động từ gửi.
pub fn takes_direction(text: &str) -> bool {
    has_motion_verb(text) || SENDING.iter().any(|m| text.contains(m))
}

/// Động từ đi qua một chỗ (飛ぶ, 泳ぐ, 渡る, 散歩する): を đánh dấu đường đi qua (空を飛ぶ, 橋を渡る).
const ROUTE: &[&str] = &[
    "飛び",
    "飛ん",
    "飛ぶ",
    "飛べ",
    "とび",
    "とん",
    "とぶ",
    "泳ぎ",
    "泳い",
    "泳ぐ",
    "およ",
    "渡り",
    "渡っ",
    "渡る",
    "わたり",
    "わたっ",
    "わたる",
    "散歩",
    "さんぽ",
];

/// Đi bộ, chạy: cũng đi với を chỉ đường (公園を歩く), trừ khi chỉ là cách đi tới đích (歩いて行く).
const WALKING: &[&str] = &[
    "歩き",
    "歩い",
    "歩く",
    "走り",
    "走っ",
    "走る",
    "あるき",
    "あるい",
    "あるく",
    "はしり",
    "はしっ",
    "はしる",
];

/// Thể て nối với động từ di chuyển (歩いて行く, 走って来る): khi đó đi bộ, chạy chỉ cách đi.
const MANNER: &[&str] = &[
    "て行",
    "て来",
    "て帰",
    "ていき",
    "ていく",
    "ていっ",
    "てき",
    "てく",
    "てかえ",
];

/// Phần câu ngay sau chỗ đang xét có động từ đi qua một chỗ không: chỗ đó nhận を chỉ đường đi qua.
fn route_after(after: &str) -> bool {
    ROUTE.iter().any(|m| after.contains(m))
        || (WALKING.iter().any(|m| after.contains(m)) && !MANNER.iter().any(|m| after.contains(m)))
}

/// Phần đề sau chỗ trống.
fn after_blank(stem: &str) -> &str {
    stem.split_once(exercise::BLANK)
        .map_or("", |(_, rest)| rest)
}

/// Chỗ trống đứng sau một từ chỉ thời điểm (７時＿＿, 日曜日＿＿): に ở đây chỉ thời điểm, へ sai thật.
pub(super) fn after_time_word(stem: &str) -> bool {
    let before = stem.split(exercise::BLANK).next().unwrap_or("").trim_end();
    before.ends_with(|c: char| c.is_ascii_digit() || ('０'..='９').contains(&c))
        || ["時", "分", "日", "曜", "月", "年", "ごろ"]
            .iter()
            .any(|t| before.ends_with(t))
}

/// Đề có ngữ cảnh để phân biệt trợ từ (câu hỏi, hội thoại, câu trích, hay một câu trọn vẹn đứng trước
/// như わたしは学生です。先生＿＿…): は/が cần ngữ cảnh mới bắt được một đáp án.
pub fn has_context(text: &str) -> bool {
    let marked = [
        "？", "?", "か。", "か、", "「", "」", "A：", "B：", "Ａ：", "Ｂ：", "A:", "B:", "\n",
    ]
    .iter()
    .any(|m| text.contains(m));
    let preceding = text
        .split_once('。')
        .is_some_and(|(_, rest)| !rest.trim().is_empty());
    marked || preceding
}

/// Trợ từ còn lại của cặp thay được cho nhau trong `text` (hoặc `None`): は↔が luôn; に↔へ khi câu có
/// động từ di chuyển và chỗ đó không chỉ thời điểm; から↔ので chỉ khi `with_cause` (bài sửa câu: cách
/// sửa ので cho biết から ở đó chỉ nguyên nhân, không phải «từ»).
fn interchangeable(x: &str, text: &str, with_cause: bool) -> Option<&'static str> {
    match x.trim() {
        "は" => Some("が"),
        "が" => Some("は"),
        "に" if takes_direction(text) && !after_time_word(text) => Some("へ"),
        "へ" if takes_direction(text) && !after_time_word(text) => Some("に"),
        "から" if with_cause => Some("ので"),
        "ので" if with_cause => Some("から"),
        _ => None,
    }
}

/// Phần khác nhau của hai chuỗi sau khi bỏ phần đầu và phần cuối giống nhau.
pub(super) fn differing_core<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    let pre: usize = a
        .char_indices()
        .zip(b.chars())
        .take_while(|((_, x), y)| x == y)
        .map(|((_, x), _)| x.len_utf8())
        .sum();
    let (ra, rb) = (&a[pre..], &b[pre..]);
    let suf: usize = ra
        .chars()
        .rev()
        .zip(rb.chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    (&ra[..ra.len() - suf], &rb[..rb.len() - suf])
}

/// Content Quality Gate, tầng ngữ nghĩa bằng code: bài có hai đáp án cùng đúng mà chỉ nhận một không.
/// Trả lời giải thích khi mơ hồ (bài không được lưu, hoặc bị gỡ khi rà lại).
pub fn ambiguous_exercise(p: &Payload) -> Option<String> {
    if let Some(why) = noted_option(p).or_else(|| super::exercise_gate::flaw(p)) {
        return Some(why);
    }
    // Chọn cách diễn đạt phù hợp: đề phải có ngữ cảnh (câu hỏi, hội thoại, câu đứng trước).
    if p.assessment_intent() == Some(exercise::Intent::ExpressionChoice) {
        let stem = match p {
            Payload::Choice(c) => Some(&c.stem),
            Payload::Cloze(c) => Some(&c.stem),
            _ => None,
        };
        if let Some(stem) = stem.filter(|s| !has_context(s)) {
            return Some(format!(
                "câu “{stem}” là bài chọn cách diễn đạt (expression_choice) nhưng không có ngữ cảnh: thêm câu \
                 hỏi, hội thoại hay câu đứng trước"
            ));
        }
    }
    match p {
        Payload::Choice(c) => {
            if let Some(why) = ambiguous_choice(&c.stem, &c.correct, &c.distractors) {
                return Some(why);
            }
            if let Some(why) = answers_a_ga_question(&c.stem, c.correct.trim()) {
                return Some(why);
            }
            let correct = c.correct.trim();
            if (correct == "へ" || correct == "に")
                && c.distractors.iter().any(|d| d.trim() == "を")
                && route_after(after_blank(&c.stem))
            {
                return Some(format!(
                    "câu “{}” cho chọn {correct} nhưng を cũng đúng (đường đi qua, như 空を飛ぶ): đổi phương án \
                     nhiễu を hoặc đổi động từ",
                    c.stem
                ));
            }
            let other = match c.correct.trim() {
                "は" => "が",
                "が" => "は",
                _ => return None,
            };
            if c.distractors.iter().any(|d| d.trim() == other) && !has_context(&c.stem) {
                return Some(format!(
                    "câu “{}” cho chọn {} nhưng {other} cũng đúng ngữ pháp khi không có ngữ cảnh: thêm câu hỏi \
                     hay hội thoại để chỉ một đáp án hợp lệ, hoặc đổi phương án nhiễu",
                    c.stem,
                    c.correct.trim()
                ));
            }
            None
        }
        Payload::Cloze(c) => {
            let model = c.answers.first()?.trim();
            if let Some(why) = answers_a_ga_question(&c.stem, model) {
                return Some(why);
            }
            let has = |x: &str| c.answers.iter().any(|a| a.trim() == x);
            if (model == "へ" || model == "に") && !has("を") && route_after(after_blank(&c.stem))
            {
                return Some(format!(
                    "câu điền “{}” chỉ nhận {model} nhưng を cũng đúng (đường đi qua, như 空を飛ぶ): ghi cả を vào \
                     answers hoặc đổi động từ",
                    c.stem
                ));
            }
            // へ chỉ hướng của động từ di chuyển hay gửi: に cũng đúng (ngược lại thì không chắc: に chỉ
            // mục đích, thời điểm thì へ sai).
            if model == "へ" && takes_direction(&c.stem) && !has("に") {
                return Some(format!(
                    "câu điền “{}” chỉ nhận へ nhưng に cũng đúng (đích đến, người nhận): ghi cả に vào answers",
                    c.stem
                ));
            }
            let other = match model {
                "は" => "が",
                "が" => "は",
                _ => return None,
            };
            if has(other) || has_context(&c.stem) {
                return None;
            }
            Some(format!(
                "câu điền “{}” chỉ nhận {model} nhưng {other} cũng đúng ngữ pháp khi không có ngữ cảnh: thêm \
                 ngữ cảnh hoặc ghi cả {other} vào answers",
                c.stem
            ))
        }
        Payload::Correction(c) => {
            let sentence = c.pieces.concat();
            let wrong = c.pieces.get(c.wrong_index)?;
            let fixes: Vec<(&str, &str)> =
                c.answers.iter().map(|a| differing_core(wrong, a)).collect();
            let fixed = |z: &str| fixes.iter().any(|(_, y)| y.trim() == z);
            // Trước động từ đi qua một chỗ, を chỉ đường đi: sửa を thành へ/に là sửa câu đúng, còn sửa
            // thành へ/に thì を cũng là cách sửa đúng.
            let after: String = c
                .pieces
                .iter()
                .skip(c.wrong_index + 1)
                .map(String::as_str)
                .collect();
            if route_after(&after) {
                for (x, y) in &fixes {
                    let y = y.trim();
                    if y != "へ" && y != "に" {
                        continue;
                    }
                    if x.trim() == "を" {
                        return Some(format!(
                            "câu “{sentence}” không thật sự sai: を trước động từ đi qua một chỗ chỉ đường đi \
                             (空を飛ぶ); bài sửa câu sai phải có lỗi thật"
                        ));
                    }
                    if !fixed("を") {
                        return Some(format!(
                            "câu “{sentence}” sửa thành {y} nhưng を cũng đúng (đường đi qua): ghi cả を vào \
                             answers"
                        ));
                    }
                }
            }
            // Cách sửa に hay へ chỉ hướng: trợ từ còn lại cũng là cách sửa đúng (ngữ cảnh không đổi
            // được điều đó).
            for (_, y) in &fixes {
                let y = y.trim();
                if let Some(other) =
                    interchangeable(y, &sentence, false).filter(|_| y == "に" || y == "へ")
                {
                    if !fixed(other) {
                        return Some(format!(
                            "câu “{sentence}” sửa thành {y} nhưng {other} cũng đúng (đích đến, người nhận): \
                             ghi cả {other} vào answers"
                        ));
                    }
                }
            }
            if has_context(&sentence) {
                return None;
            }
            if let Some((x, y)) = fixes.iter().find(|(x, y)| {
                !x.is_empty() && interchangeable(x, &sentence, true) == Some(y.trim())
            }) {
                return Some(format!(
                    "câu “{sentence}” không thật sự sai: đổi {x} thành {y} chỉ đổi sắc thái, cả hai đều \
                     đúng ngữ pháp; bài sửa câu sai phải có lỗi thật"
                ));
            }
            // Cách sửa là は hay が mà không có ngữ cảnh: trợ từ còn lại cũng là cách sửa đúng.
            fixes.iter().find_map(|(_, y)| {
                let other = match y.trim() {
                    "は" => "が",
                    "が" => "は",
                    _ => return None,
                };
                (!fixed(other)).then(|| {
                    format!(
                        "câu “{sentence}” sửa thành {} nhưng {other} cũng đúng khi không có ngữ cảnh: ghi cả \
                         {other} vào answers hoặc thêm ngữ cảnh",
                        y.trim()
                    )
                })
            })
        }
        _ => None,
    }
}

fn japanese_char(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}')
}

/// Phương án hay đáp án tiếng Nhật còn ghi chú trong ngoặc (`に（destination）`): AI chép cả tên mẫu kèm
/// ghi chú phân biệt nghĩa từ danh sách mẫu, lộ đáp án hoặc làm phương án trông lạ. Phương án tiếng Việt
/// (nghĩa, có thể có ngoặc) thì không xét.
fn noted_option(p: &Payload) -> Option<String> {
    let options: Vec<&String> = match p {
        Payload::Choice(c) => std::iter::once(&c.correct).chain(&c.distractors).collect(),
        Payload::Cloze(c) => c.answers.iter().collect(),
        Payload::Correction(c) => c.answers.iter().collect(),
        _ => return None,
    };
    options
        .into_iter()
        .find(|o| o.chars().any(japanese_char) && o.contains(['（', '(']))
        .map(|o| {
            format!(
                "phương án “{o}” còn ghi chú trong ngoặc (chép từ tên mẫu): chỉ ghi phần tiếng Nhật, như ở \
                 câu thật"
            )
        })
}

/// Từ để hỏi đi với が (だれが, 何が…): câu trả lời đặt thông tin mới vào chủ ngữ nên dùng が, không dùng
/// は.
const GA_QUESTIONS: &[&str] = &[
    "だれが",
    "誰が",
    "何が",
    "なにが",
    "どれが",
    "どちらが",
    "どこが",
];

/// Đề có câu hỏi «từ để hỏi + が» mà đáp án là は: sai (trả lời だれが phải là が).
fn answers_a_ga_question(stem: &str, answer: &str) -> Option<String> {
    let q = GA_QUESTIONS.iter().find(|q| stem.contains(**q))?;
    (answer == "は").then(|| {
        format!(
            "câu “{stem}” trả lời câu hỏi {q} nên phải dùng が, không phải は (thông tin mới nằm ở chủ ngữ)"
        )
    })
}

/// Kết quả rà lại bài đã lưu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sweep {
    /// Bài đã gỡ (id, mục).
    pub retired: Vec<(i64, i64)>,
}

/// Rà lại bài AI soạn còn dùng bằng [`ambiguous_exercise`]: bài mơ hồ thì gỡ (đặt `retired_at`, lượt
/// cũ vẫn trỏ tới) và ghi một dòng vấn đề nguồn `gate`. Bài sếp sửa tay hay có đáp án sếp đã thêm thì
/// không đụng (sếp đã xem bài đó). Chạy lại nhiều lần cũng chỉ gỡ một lần.
pub fn sweep_stored(conn: &Connection, now: DateTime<Utc>) -> Result<Sweep> {
    let mut out = Sweep::default();
    for row in exercise::active_ai_exercises(conn)? {
        if !row.extra_answers.is_empty() {
            continue;
        }
        // Bài luyện của mẫu (không phải bài phân biệt hai mẫu) còn phải hỏi đúng mẫu đó.
        let off_target = || -> Result<Option<String>> {
            if row.purpose != exercise::PURPOSE_PRACTICE || row.contrast_with.is_some() {
                return Ok(None);
            }
            let key = crate::content::item_key(conn, row.item_id)?.unwrap_or_default();
            Ok(super::exercise_gate::off_target(&key, &row.payload))
        };
        let why = match ambiguous_exercise(&row.payload) {
            Some(w) => Some(w),
            None => off_target()?,
        };
        if let Some(why) = why {
            exercise::retire_with_issue(conn, row.id, None, exercise::ISSUE_GATE, &why, now)?;
            out.retired.push((row.id, row.item_id));
        }
    }
    Ok(out)
}

/// Câu chỉ cho chọn một đáp án mà có hai đáp án hợp lệ không: đáp án là へ hay に, phương án nhiễu có
/// trợ từ còn lại, và chỗ trống chỉ đích đến của động từ di chuyển. Không cấm へ và に cùng xuất hiện:
/// に chỉ người nhận, chỉ thời điểm… thì へ là phương án nhiễu sai thật. Trả lời giải thích khi mơ hồ.
pub fn ambiguous_choice(stem: &str, correct: &str, distractors: &[String]) -> Option<String> {
    let c = correct.trim();
    let other = match c {
        "へ" => "に",
        "に" => "へ",
        _ => return None,
    };
    if !distractors.iter().any(|d| d.trim() == other) {
        return None;
    }
    if !takes_direction(stem) || after_time_word(stem) {
        return None;
    }
    Some(format!(
        "câu “{stem}” chỉ cho chọn một đáp án nhưng nhận cả {c} lẫn {other} (đích đến của động từ di chuyển): \
         đổi phương án nhiễu {other} sang trợ từ sai thật, hoặc viết lại đề cho chỉ một đáp án hợp lệ"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_fundamental_forms_only() {
        assert_eq!(fundamental_form("〜た"), Some(Form::Ta));
        assert_eq!(fundamental_form("〜て"), Some(Form::Te));
        assert_eq!(fundamental_form("〜ない"), Some(Form::Nai));
        assert_eq!(
            fundamental_form("〜える / 〜られる（potential）"),
            Some(Form::Potential)
        );
        assert_eq!(
            fundamental_form("〜れる / 〜られる（passive）"),
            Some(Form::Passive)
        );
        assert_eq!(fundamental_form("〜て（reason）"), None);
        assert_eq!(fundamental_form("〜てください"), None);
        assert_eq!(fundamental_form("〜たら"), None);
    }

    #[test]
    fn conjugates_by_rule() {
        let ta = |b: &str| {
            conjugations(b, Form::Ta)
                .into_iter()
                .map(|(f, _)| f)
                .collect::<Vec<_>>()
        };
        assert_eq!(ta("買う"), vec!["買った"]);
        assert_eq!(ta("飲む"), vec!["飲んだ"]);
        assert_eq!(ta("書く"), vec!["書いた"]);
        assert_eq!(ta("行く"), vec!["行った"]);
        assert_eq!(ta("泳ぐ"), vec!["泳いだ"]);
        assert_eq!(ta("話す"), vec!["話した"]);
        assert_eq!(ta("勉強する"), vec!["勉強した"]);
        assert_eq!(ta("来る"), vec!["来た"]);
        // Đuôi る: nhóm 2 hay nhóm 1, nhận cả hai.
        assert_eq!(ta("食べる"), vec!["食べた", "食べった"]);
        assert_eq!(
            row_family("帰る", "帰った", Form::Ta).unwrap(),
            Family::UTsuRu
        );
        assert_eq!(
            row_family("食べる", "食べた", Form::Ta).unwrap(),
            Family::Ichidan
        );
        assert!(row_family("書く", "書った", Form::Ta)
            .unwrap_err()
            .contains("書いた"));
        assert_eq!(
            row_family("買う", "買わない", Form::Nai).unwrap(),
            Family::GodanU
        );
        assert_eq!(
            row_family("来る", "来られる", Form::Passive).unwrap(),
            Family::Kuru
        );
        assert_eq!(
            row_family("書く", "書ける", Form::Potential).unwrap(),
            Family::Godan
        );
    }

    #[test]
    fn a_correct_but_incomplete_table_is_rejected() {
        // Bảng của bài 〜た ngày 12/12/2026: đúng nhưng thiếu う・つ・る, ぐ, す.
        let partial = [
            ("書く", "書いた"),
            ("飲む", "飲んだ"),
            ("行く", "行った"),
            ("見る", "見た"),
            ("する", "した"),
            ("来る", "来た"),
        ];
        let err = check_table(Form::Ta, &partial).unwrap_err();
        assert!(
            err.contains("う・つ・る") && err.contains("ぐ") && err.contains("đuôi す"),
            "{err}"
        );
        let full = [
            ("買う", "買った"),
            ("飲む", "飲んだ"),
            ("書く", "書いた"),
            ("泳ぐ", "泳いだ"),
            ("話す", "話した"),
            ("行く", "行った"),
            ("食べる", "食べた"),
            ("する", "した"),
            ("来る", "来た"),
        ];
        assert!(check_table(Form::Ta, &full).is_ok());
        assert!(check_table(Form::Ta, &[]).is_err());
        let nai = [
            ("書く", "書かない"),
            ("買う", "買わない"),
            ("食べる", "食べない"),
            ("する", "しない"),
            ("来る", "来ない"),
        ];
        // Đủ số nhóm nhưng thiếu ngoại lệ riêng của thể ない.
        let err = check_table(Form::Nai, &nai).unwrap_err();
        assert!(err.contains("ある → ない"), "{err}");
        let mut nai_full = nai.to_vec();
        nai_full.push(("ある", "ない"));
        assert!(check_table(Form::Nai, &nai_full).is_ok());
    }

    #[test]
    fn each_form_has_its_own_checklist() {
        // Thể khả năng: bảng có nhóm 1, nhóm 2, する, 来る nhưng chia theo quy tắc của thể này.
        let potential = [
            ("書く", "書ける"),
            ("食べる", "食べられる"),
            ("勉強する", "勉強できる"),
            ("来る", "来られる"),
        ];
        assert!(check_table(Form::Potential, &potential).is_ok());
        // する ở thể khả năng là できる, không phải される.
        assert!(check_table(Form::Potential, &[("する", "される")])
            .unwrap_err()
            .contains("できる"));
        // Thể bị động cần riêng mục う → われる; cùng bảng đó với thể khả năng không cần.
        let passive = [
            ("書く", "書かれる"),
            ("食べる", "食べられる"),
            ("する", "される"),
            ("来る", "来られる"),
        ];
        let err = check_table(Form::Passive, &passive).unwrap_err();
        assert!(err.contains("買われる"), "{err}");
        let mut passive_full = passive.to_vec();
        passive_full.push(("買う", "買われる"));
        assert!(check_table(Form::Passive, &passive_full).is_ok());
        assert!(row_family("買う", "買あれる", Form::Passive).is_err());
        // Lời nhắc nêu quy tắc của đúng thể đó, kèm điều phải nói ngoài bảng.
        let p = table_instruction(Form::Potential);
        assert!(
            p.contains("u → e + る") && p.contains("できる") && p.contains("が"),
            "{p}"
        );
        let t = table_instruction(Form::Ta);
        assert!(t.contains("bỏ る + た") && !t.contains("られる"), "{t}");
    }

    #[test]
    fn he_and_ni_with_a_motion_verb_is_ambiguous() {
        let d = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            ambiguous_choice("あした、京都＿＿行きます。", "へ", &d(&["を", "に", "は"])).is_some()
        );
        assert!(
            ambiguous_choice("あした、京都＿＿行きます。", "へ", &d(&["を", "で", "は"])).is_none()
        );
        // に chỉ người nhận: へ không thay được.
        assert!(
            ambiguous_choice("友達＿＿本を見せます。", "に", &d(&["へ", "を", "で"])).is_none()
        );
    }
}
