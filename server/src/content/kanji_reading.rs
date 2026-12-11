//! Cách đọc của một chữ Hán bên trong một từ (学 trong 学生 đọc là がく), tính bằng cách ghép cách đọc
//! của từ với âm On/Kun của từng chữ (KANJIDIC2), có tính biến âm (連濁: か→が…) và âm ngắt (促音:
//! がく→がっ). Chỉ trả kết quả khi mọi cách ghép hợp lệ đều cho cùng một cách đọc; từ đọc đặc biệt
//! (今日 きょう, 大人 おとな) thì không có kết quả, giao diện không hiện gì thay vì đoán.

/// Kana về hiragana (katakana → hiragana), giữ nguyên ký tự khác.
pub fn to_hiragana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Kana (hiragana, katakana, trường âm).
pub fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー')
}

/// Dạng dùng để ghép của một âm KANJIDIC2: On (katakana) về hiragana; Kun bỏ dấu «-» và phần đuôi
/// okurigana sau dấu «.» (た.べる → た).
pub fn reading_stem(r: &str) -> String {
    let r = r.trim().trim_matches('-');
    let stem = r.split('.').next().unwrap_or(r);
    to_hiragana(stem)
}

/// Biến âm đục của mora đầu (連濁).
fn voiced(c: char) -> Option<char> {
    let (from, to) = (
        "かきくけこさしすせそたちつてとはひふへほ",
        "がぎぐげござじずぜぞだぢづでどばびぶべぼ",
    );
    from.chars()
        .position(|x| x == c)
        .and_then(|i| to.chars().nth(i))
}

fn semi_voiced(c: char) -> Option<char> {
    "はひふへほ"
        .chars()
        .position(|x| x == c)
        .and_then(|i| "ぱぴぷぺぽ".chars().nth(i))
}

/// Các biến thể có thể của một âm trong từ: nguyên dạng, biến âm đục/bán đục ở đầu, âm ngắt ở cuối.
fn variants(stem: &str) -> Vec<String> {
    let mut out = vec![stem.to_string()];
    let chars: Vec<char> = stem.chars().collect();
    let Some(&first) = chars.first() else {
        return out;
    };
    for v in [voiced(first), semi_voiced(first)].into_iter().flatten() {
        let mut s = String::new();
        s.push(v);
        s.extend(&chars[1..]);
        out.push(s);
    }
    let base = out.clone();
    for s in base {
        let cs: Vec<char> = s.chars().collect();
        if cs.len() >= 2 && matches!(cs[cs.len() - 1], 'つ' | 'く' | 'ち' | 'き') {
            let mut t: String = cs[..cs.len() - 1].iter().collect();
            t.push('っ');
            out.push(t);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Cách đọc của một chữ Hán trong một từ cụ thể.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InWord {
    /// Phần cách đọc của từ ứng với chữ này (学 trong 学校: がっ).
    pub surface: String,
    /// Âm gốc trong dữ liệu (ガク; âm Kun ghi phần gốc bằng hiragana). `None` khi nhiều âm gốc cùng cho
    /// một kết quả.
    pub base: Option<String>,
    /// Âm biến đổi trong từ này (biến âm đục, âm ngắt): không phải một âm mới của chữ.
    pub sound_change: bool,
}

/// Một âm có thể của một ký tự: phần cách đọc trong từ, âm gốc để hiển thị, có biến âm không.
#[derive(Clone)]
struct Cand {
    chars: Vec<char>,
    base: String,
    changed: bool,
}

/// Cách đọc của chữ `target` trong từ `word` đọc là `reading`. `readings_of` trả âm On/Kun (dạng
/// KANJIDIC2) của một chữ Hán. `None` khi không ghép được, hoặc các cách ghép cho kết quả khác nhau:
/// từ đọc đặc biệt như 今日 (きょう), 大人 (おとな), 明日 (あした) không chia được theo từng chữ, nên
/// chỉ hiện cách đọc của cả từ.
pub fn kanji_reading_in_word(
    word: &str,
    reading: &str,
    target: char,
    readings_of: &dyn Fn(char) -> Vec<String>,
) -> Option<InWord> {
    let chars: Vec<char> = word.chars().collect();
    if !chars.contains(&target) {
        return None;
    }
    let reading: Vec<char> = to_hiragana(reading).chars().collect();
    // Âm có thể của từng chữ Hán trong từ (々 lặp lại chữ trước).
    let mut cands: Vec<Vec<Cand>> = Vec::with_capacity(chars.len());
    for (i, &c) in chars.iter().enumerate() {
        if is_kana(c) {
            cands.push(Vec::new());
            continue;
        }
        let src = if c == '々' && i > 0 { chars[i - 1] } else { c };
        let mut list: Vec<Cand> = Vec::new();
        for r in readings_of(src) {
            let stem = reading_stem(&r);
            if stem.is_empty() {
                continue;
            }
            // Âm On giữ katakana như dữ liệu gốc; âm Kun ghi phần gốc.
            let base = if r.chars().any(|c| ('ァ'..='ヶ').contains(&c)) {
                r.trim_matches('-').to_string()
            } else {
                stem.clone()
            };
            for v in variants(&stem) {
                list.push(Cand {
                    changed: v != stem,
                    chars: v.chars().collect(),
                    base: base.clone(),
                });
            }
        }
        if list.is_empty() {
            return None;
        }
        cands.push(list);
    }
    let at = chars.iter().position(|&c| c == target)?;
    let mut found: Option<InWord> = None;
    let mut conflict = false;
    let mut path: Vec<Pick> = Vec::new();
    search(
        &chars,
        &reading,
        &cands,
        0,
        0,
        &mut path,
        &mut |p: &[Pick]| {
            // Cách đọc của chữ đích ở lần xuất hiện đầu tiên.
            let (start, len, k) = p[at];
            let surface: String = reading[start..start + len].iter().collect();
            let cand = k.map(|k| &cands[at][k]);
            let next = InWord {
                surface,
                base: cand.map(|c| c.base.clone()),
                sound_change: cand.is_some_and(|c| c.changed),
            };
            match &mut found {
                None => found = Some(next),
                Some(f) if f.surface != next.surface => conflict = true,
                // Cùng phần đọc từ hai âm gốc khác nhau: không ghi âm gốc.
                Some(f) if f.base != next.base => {
                    f.base = None;
                    f.sound_change = f.sound_change && next.sound_change;
                }
                _ => {}
            }
        },
    );
    if conflict {
        None
    } else {
        found
    }
}

/// Các âm có thể của từng ký tự của từ (rỗng ở ký tự kana).
type Candidates = [Vec<Cand>];
/// (vị trí bắt đầu, độ dài, âm đã chọn) phần cách đọc của một ký tự; kana không có âm chọn.
type Pick = (usize, usize, Option<usize>);

/// Duyệt mọi cách ghép: ký tự thứ `i` của từ bắt đầu ở vị trí `j` của cách đọc.
fn search(
    chars: &[char],
    reading: &[char],
    cands: &Candidates,
    i: usize,
    j: usize,
    path: &mut Vec<Pick>,
    found: &mut dyn FnMut(&[Pick]),
) {
    if i == chars.len() {
        if j == reading.len() {
            found(path);
        }
        return;
    }
    let c = chars[i];
    if is_kana(c) {
        let want = to_hiragana(&c.to_string()).chars().next().unwrap_or(c);
        if reading.get(j) == Some(&want) {
            path.push((j, 1, None));
            search(chars, reading, cands, i + 1, j + 1, path, found);
            path.pop();
        }
        return;
    }
    for (k, cand) in cands[i].iter().enumerate() {
        let end = j + cand.chars.len();
        if end <= reading.len() && reading[j..end] == cand.chars[..] {
            path.push((j, cand.chars.len(), Some(k)));
            search(chars, reading, cands, i + 1, end, path, found);
            path.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kd(c: char) -> Vec<String> {
        let v: &[&str] = match c {
            '学' => &["ガク", "まな.ぶ"],
            '生' => &["セイ", "ショウ", "い.きる", "う.まれる", "なま", "-う"],
            '校' => &["コウ", "キョウ"],
            '食' => &["ショク", "ジキ", "く.う", "た.べる"],
            '日' => &["ニチ", "ジツ", "ひ", "-び", "-か"],
            '今' => &["コン", "キン", "いま"],
            '本' => &["ホン", "もと"],
            '人' => &["ジン", "ニン", "ひと", "-り", "-と"],
            '大' => &["ダイ", "タイ", "おお-", "おお.きい", "-おお.いに"],
            '明' => &[
                "メイ",
                "ミョウ",
                "ミン",
                "あ.かり",
                "あか.るい",
                "あき.らか",
                "あ.ける",
                "あ.く",
                "あ.くる",
                "あ.かす",
            ],
            '々' => &[],
            _ => &[],
        };
        v.iter().map(|s| s.to_string()).collect()
    }

    fn r(w: &str, reading: &str, t: char) -> Option<String> {
        kanji_reading_in_word(w, reading, t, &kd).map(|x| x.surface)
    }

    #[test]
    fn on_and_kun_readings_with_okurigana() {
        assert_eq!(r("学生", "がくせい", '学').as_deref(), Some("がく"));
        assert_eq!(r("学生", "がくせい", '生').as_deref(), Some("せい"));
        assert_eq!(r("食べる", "たべる", '食').as_deref(), Some("た"));
        assert_eq!(r("学ぶ", "まなぶ", '学').as_deref(), Some("まな"));
    }

    #[test]
    fn sound_changes_are_recognised() {
        // 促音: がく → がっ.
        assert_eq!(r("学校", "がっこう", '学').as_deref(), Some("がっ"));
        // 連濁: ひと → びと.
        assert_eq!(r("人々", "ひとびと", '人').as_deref(), Some("ひと"));
        assert_eq!(
            r("日本", "にほん", '本').as_deref(),
            None,
            "にほん: 日 không có âm に"
        );
    }

    #[test]
    fn sound_change_keeps_the_base_reading() {
        let x = kanji_reading_in_word("学校", "がっこう", '学', &kd).unwrap();
        assert_eq!(x.surface, "がっ");
        assert_eq!(x.base.as_deref(), Some("ガク"));
        assert!(x.sound_change, "がっ là ガク biến âm, không phải âm On mới");
        let x = kanji_reading_in_word("学生", "がくせい", '学', &kd).unwrap();
        assert_eq!(x.base.as_deref(), Some("ガク"));
        assert!(!x.sound_change);
        let x = kanji_reading_in_word("学ぶ", "まなぶ", '学', &kd).unwrap();
        assert_eq!(x.base.as_deref(), Some("まな"));
    }

    #[test]
    fn special_readings_give_nothing() {
        assert_eq!(r("今日", "きょう", '今'), None);
        assert_eq!(r("今日", "きょう", '日'), None);
        assert_eq!(r("大人", "おとな", '大'), None);
        assert_eq!(r("大人", "おとな", '人'), None);
        assert_eq!(r("明日", "あした", '明'), None);
        assert_eq!(r("明日", "あした", '日'), None);
        assert_eq!(r("学生", "がくせい", '本'), None, "chữ không có trong từ");
    }

    #[test]
    fn stems_and_kana() {
        assert_eq!(reading_stem("た.べる"), "た");
        assert_eq!(reading_stem("-び"), "び");
        assert_eq!(reading_stem("ガク"), "がく");
        assert_eq!(to_hiragana("カタカナ"), "かたかな");
    }
}
