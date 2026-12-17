//! Âm Hán Việt của chữ và của từ, từ hai nguồn: `kVietnamese` của Unihan và `vietnam` của KANJIDIC2.
//!
//! Unihan trộn cả âm Nôm (東 «đang», 年 «nên», 掛 «quẩy»), nên KANJIDIC2 là nguồn chính; âm có ở cả hai
//! nguồn đứng trước. Chữ mà cả hai nguồn không đưa được âm chính lên đầu thì theo bảng [`MAIN`] soát tay.
//! AI không tham gia: sửa ở đây là sửa tại nguồn cho mọi màn.

/// Nhiều nhất chừng này âm được hiện cho một chữ (âm chính và một âm khác).
const MAX_SHOWN: usize = 2;

/// Âm chính soát tay cho các chữ N5–N2 mà phép chọn tự động ra âm ít dùng, âm Nôm hoặc âm sai.
const MAIN: &[(&str, &str)] = &[
    ("行", "hành"),
    ("時", "thời"),
    ("当", "đương"),
    ("強", "cường"),
    ("台", "đài"),
    ("番", "phiên"),
    ("乗", "thừa"),
    ("医", "y"),
    ("横", "hoành"),
    ("読", "độc"),
    ("薬", "dược"),
    ("温", "ôn"),
    ("姉", "tỷ"),
    ("発", "phát"),
    ("数", "số"),
    ("参", "tham"),
    ("将", "tướng"),
    ("守", "thủ"),
    ("復", "phục"),
    ("単", "đơn"),
    ("抵", "để"),
    ("営", "doanh"),
    ("示", "thị"),
    ("収", "thu"),
    ("担", "đảm"),
    ("否", "phủ"),
    ("未", "vị"),
    ("豊", "phong"),
    ("択", "trạch"),
    ("徴", "trưng"),
    ("属", "thuộc"),
    ("沖", "xung"),
    ("縄", "thằng"),
    ("桜", "anh"),
    ("継", "kế"),
    ("斉", "tề"),
    ("湿", "thấp"),
    ("寄", "ký"),
    ("区", "khu"),
    ("冠", "quan"),
    ("滝", "long"),
    ("晩", "vãn"),
    ("呂", "lữ"),
    ("椅", "ỷ"),
    ("泡", "bào"),
    ("挟", "hiệp"),
    ("梯", "thê"),
    ("噂", "tổn"),
    ("摸", "mô"),
    ("机", "kỷ"),
    ("予", "dự"),
    ("画", "họa"),
    ("着", "trước"),
    ("戦", "chiến"),
    ("伝", "truyền"),
    ("芸", "nghệ"),
    ("政", "chính"),
    ("両", "lưỡng"),
    ("縦", "tung"),
    ("住", "trú"),
    ("容", "dung"),
    ("溶", "dung"),
    ("条", "điều"),
    ("巣", "sào"),
    ("腹", "phúc"),
    ("推", "suy"),
    ("仮", "giả"),
    ("県", "huyện"),
    ("陥", "hãm"),
    ("層", "tầng"),
    ("濃", "nồng"),
    ("怖", "bố"),
    ("延", "diên"),
    ("設", "thiết"),
    ("肩", "kiên"),
];

/// Từ mà một chữ đọc khác âm chính của nó.
const WORDS: &[(&str, &str)] = &[
    ("社長", "xã trưởng"),
    ("部長", "bộ trưởng"),
    ("課長", "khóa trưởng"),
    ("校長", "hiệu trưởng"),
    ("店長", "điếm trưởng"),
    ("市長", "thị trưởng"),
    ("会長", "hội trưởng"),
    ("院長", "viện trưởng"),
    ("成長", "thành trưởng"),
    ("自分", "tự phận"),
    ("銀行", "ngân hàng"),
    ("音楽", "âm nhạc"),
    ("楽器", "nhạc khí"),
    ("首相", "thủ tướng"),
    ("将来", "tương lai"),
    ("困難", "khốn nan"),
    ("災難", "tai nạn"),
    ("朝鮮", "triều tiên"),
];

/// Nguyên âm và năm thanh: huyền, sắc, hỏi, ngã, nặng.
const VOWELS: [&str; 12] = [
    "aàáảãạ",
    "ăằắẳẵặ",
    "âầấẩẫậ",
    "eèéẻẽẹ",
    "êềếểễệ",
    "iìíỉĩị",
    "oòóỏõọ",
    "ôồốổỗộ",
    "ơờớởỡợ",
    "uùúủũụ",
    "ưừứửữự",
    "yỳýỷỹỵ",
];

/// Dấu thanh rời (dữ liệu nguồn có chỗ viết tách dấu), cùng thứ tự với [`VOWELS`].
const MARKS: [char; 5] = ['\u{300}', '\u{301}', '\u{309}', '\u{303}', '\u{323}'];

/// Nguyên âm không thanh và số thanh (0: thanh ngang) của một chữ cái.
fn split_tone(c: char) -> (char, usize) {
    for row in VOWELS {
        if let Some(i) = row.chars().position(|x| x == c) {
            return (row.chars().next().unwrap_or(c), i);
        }
    }
    (c, 0)
}

/// Chữ thường, dấu thanh viết liền với nguyên âm.
fn clean(s: &str) -> String {
    let mut out: Vec<char> = Vec::new();
    for c in s.trim().to_lowercase().chars() {
        let Some(tone) = MARKS.iter().position(|m| *m == c) else {
            out.push(c);
            continue;
        };
        let joined = out.last().and_then(|v| {
            VOWELS
                .iter()
                .find(|r| r.starts_with(*v))
                .and_then(|r| r.chars().nth(tone + 1))
        });
        match joined {
            Some(j) => {
                out.pop();
                out.push(j);
            }
            None => out.push(c),
        }
    }
    out.into_iter().collect()
}

/// Khoá so hai cách viết của một âm: bỏ khác biệt ở chỗ đặt dấu thanh (thuỷ, thủy) và i/y (lí, lý).
fn key(s: &str) -> String {
    let (mut base, mut tone) = (String::new(), 0);
    for c in clean(s).chars() {
        let (v, t) = split_tone(c);
        tone = tone.max(t);
        base.push(if v == 'y' { 'i' } else { v });
    }
    format!("{base}{tone}")
}

/// Âm Hán Việt của chữ `literal`, âm chính đứng đầu, nhiều nhất [`MAX_SHOWN`] âm. Rỗng khi hai nguồn đều
/// không có.
pub fn resolve(literal: &str, unihan: &[String], kanjidic2: &[String]) -> Vec<String> {
    let (u, k): (Vec<String>, Vec<String>) = (
        unihan.iter().map(|s| clean(s)).collect(),
        kanjidic2.iter().map(|s| clean(s)).collect(),
    );
    // Không có KANJIDIC2 thì chỉ còn Unihan.
    let base = if k.is_empty() { &u } else { &k };
    if base.is_empty() {
        return Vec::new();
    }
    let main = MAIN
        .iter()
        .find(|(c, _)| *c == literal)
        .map(|(_, r)| r.to_string())
        .or_else(|| {
            u.iter()
                .find_map(|x| k.iter().find(|y| key(x) == key(y)))
                .cloned()
        })
        .unwrap_or_else(|| base[0].clone());
    let mut out = vec![main];
    for r in base {
        if out.len() >= MAX_SHOWN {
            break;
        }
        if !out.iter().any(|o| key(o) == key(r)) {
            out.push(r.clone());
        }
    }
    out
}

/// Âm Hán Việt của từ `written` ghép từ âm chính của từng chữ (`main_of`). `None` khi từ không có chữ Hán
/// hoặc có chữ chưa có âm.
pub fn of_word(written: &str, main_of: impl Fn(&str) -> Option<String>) -> Option<String> {
    if let Some((_, hv)) = WORDS.iter().find(|(w, _)| *w == written) {
        return Some(hv.to_string());
    }
    let mut out = Vec::new();
    for c in written
        .chars()
        .filter(|c| super::is_kanji(*c) && *c != '々')
    {
        out.push(main_of(&c.to_string())?);
    }
    (!out.is_empty()).then(|| out.join(" "))
}

/// Hai cách viết của cùng một chuỗi âm.
pub fn same(a: &str, b: &str) -> bool {
    let keys = |s: &str| s.split_whitespace().map(key).collect::<Vec<_>>();
    keys(a) == keys(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn nom_readings_of_unihan_do_not_win() {
        // 東 ở Unihan có «đang» đứng trước «đông».
        assert_eq!(
            resolve("東", &v(&["đang", "đông"]), &v(&["Đông"])),
            ["đông"]
        );
        assert_eq!(resolve("年", &v(&["nên"]), &v(&["Niên"])), ["niên"]);
        assert_eq!(resolve("掛", &v(&["quẩy"]), &v(&["Quải"])), ["quải"]);
        // Âm có ở cả hai nguồn lên đầu dù KANJIDIC2 xếp sau.
        assert_eq!(
            resolve("会", &v(&["hội"]), &v(&["Cối", "Hội", "Hụi"])),
            ["hội", "cối"]
        );
        // Khác chỗ đặt dấu vẫn là một âm.
        assert_eq!(
            resolve("水", &v(&["thuỷ"]), &v(&["Thủy"])),
            ["thủy"],
            "không lặp hai cách viết"
        );
    }

    #[test]
    fn hand_checked_readings_come_first() {
        let k = v(&["Hành", "Hạnh", "Hàng", "Hạng"]);
        assert_eq!(resolve("行", &v(&["hàng"]), &k), ["hành", "hạnh"]);
        assert_eq!(resolve("晩", &[], &v(&["Hào", "Mạn"]))[0], "vãn");
        // Chỉ có Unihan thì dùng Unihan; không có gì thì rỗng.
        assert_eq!(resolve("休", &v(&["hưu"]), &[]), ["hưu"]);
        assert!(resolve("学", &[], &[]).is_empty());
    }

    #[test]
    fn a_word_is_read_from_its_kanji() {
        let main = |c: &str| match c {
            "行" => Some("hành".to_string()),
            "時" => Some("thời".to_string()),
            "間" => Some("gian".to_string()),
            _ => None,
        };
        assert_eq!(of_word("行く", main).as_deref(), Some("hành"));
        assert_eq!(of_word("時間", main).as_deref(), Some("thời gian"));
        assert_eq!(of_word("時々", main).as_deref(), Some("thời"));
        assert_eq!(of_word("銀行", main).as_deref(), Some("ngân hàng"));
        assert_eq!(of_word("学校", main), None, "thiếu âm thì không ghép dở");
        assert_eq!(of_word("あさって", main), None);
        assert!(same("Thuỷ", "thủy") && !same("đang", "đông"));
        // Dấu viết tách trong dữ liệu nguồn.
        assert!(same("bi\u{300}nh", "bình"));
        assert_eq!(clean("Bi\u{300}nh"), "bình");
    }
}
