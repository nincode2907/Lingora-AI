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
//! Tầng 3 (dễ hiểu, ví dụ tự nhiên) kiểm bằng mắt trên tập mẫu, không nằm ở đây.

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
    "きます",
    "きました",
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
    if !has_motion_verb(stem) {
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
