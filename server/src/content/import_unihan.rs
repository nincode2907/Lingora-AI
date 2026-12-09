//! Unihan: lấy âm Hán Việt (`kVietnamese`) từ các tệp `Unihan_*.txt`.
//!
//! Dòng có dạng `U+5B78<TAB>kVietnamese<TAB>học`; một chữ có thể có nhiều âm cách nhau bằng dấu cách.

/// Mọi dòng `kVietnamese` trong một tệp: (chữ, các âm).
pub fn parse_kvietnamese(text: &str) -> Vec<(char, Vec<String>)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let cp = parts.next()?;
            let field = parts.next()?;
            let value = parts.next()?;
            if field != "kVietnamese" {
                return None;
            }
            let code = u32::from_str_radix(cp.strip_prefix("U+")?, 16).ok()?;
            let ch = char::from_u32(code)?;
            let readings: Vec<String> = value.split_whitespace().map(str::to_string).collect();
            if readings.is_empty() {
                None
            } else {
                Some((ch, readings))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_kvietnamese_lines() {
        let text = "# comment\nU+5B66\tkMandarin\txué\nU+5B78\tkVietnamese\thọc\nU+672C\tkVietnamese\tbản bổn\nbad line\n";
        let got = parse_kvietnamese(text);
        assert_eq!(
            got,
            vec![
                ('學', vec!["học".to_string()]),
                ('本', vec!["bản".to_string(), "bổn".to_string()]),
            ]
        );
    }
}
