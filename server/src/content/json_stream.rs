//! Đọc một mảng lớn trong object JSON gốc theo từng phần tử, không dựng cả cây trong bộ nhớ.
//!
//! Dùng cho JMdict (khoá `words`) và KANJIDIC2 (khoá `characters`) của jmdict-simplified.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor,
};

/// Gọi `f` cho từng phần tử của mảng `field` trong object gốc. Các khoá khác được bỏ qua.
/// Trả về `false` nếu object không có khoá `field`. `f` trả lỗi thì dừng đọc.
pub fn for_each_in_array<T, F>(bytes: &[u8], field: &str, mut f: F) -> anyhow::Result<bool>
where
    T: DeserializeOwned,
    F: FnMut(T) -> anyhow::Result<()>,
{
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let found = RootSeed {
        field,
        f: &mut f,
        _item: PhantomData::<T>,
    }
    .deserialize(&mut de)?;
    de.end()?;
    Ok(found)
}

struct RootSeed<'a, T, F> {
    field: &'a str,
    f: &'a mut F,
    _item: PhantomData<T>,
}

impl<'de, T, F> DeserializeSeed<'de> for RootSeed<'_, T, F>
where
    T: DeserializeOwned,
    F: FnMut(T) -> anyhow::Result<()>,
{
    type Value = bool;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<bool, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de, T, F> Visitor<'de> for RootSeed<'_, T, F>
where
    T: DeserializeOwned,
    F: FnMut(T) -> anyhow::Result<()>,
{
    type Value = bool;

    fn expecting(&self, fm: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(fm, "object JSON có mảng `{}`", self.field)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let RootSeed { field, f, .. } = self;
        let mut found = false;
        while let Some(key) = map.next_key::<String>()? {
            if key == field {
                map.next_value_seed(ArraySeed {
                    f: &mut *f,
                    _item: PhantomData::<T>,
                })?;
                found = true;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(found)
    }
}

struct ArraySeed<'a, T, F> {
    f: &'a mut F,
    _item: PhantomData<T>,
}

impl<'de, T, F> DeserializeSeed<'de> for ArraySeed<'_, T, F>
where
    T: DeserializeOwned,
    F: FnMut(T) -> anyhow::Result<()>,
{
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de, T, F> Visitor<'de> for ArraySeed<'_, T, F>
where
    T: DeserializeOwned,
    F: FnMut(T) -> anyhow::Result<()>,
{
    type Value = ();

    fn expecting(&self, fm: &mut fmt::Formatter<'_>) -> fmt::Result {
        fm.write_str("mảng JSON")
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        let f = self.f;
        while let Some(item) = seq.next_element::<T>()? {
            if let Err(e) = f(item) {
                return Err(<S::Error as de::Error>::custom(format!("{e:#}")));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Item {
        id: u32,
    }

    #[test]
    fn streams_named_array_and_skips_other_keys() {
        let json = br#"{"version":"1","tags":{"n":"noun"},"words":[{"id":1,"x":[1,2]},{"id":2}],"after":true}"#;
        let mut ids = Vec::new();
        let found = for_each_in_array::<Item, _>(json, "words", |it| {
            ids.push(it.id);
            Ok(())
        })
        .unwrap();
        assert!(found);
        assert_eq!(ids, [1, 2]);
    }

    #[test]
    fn reports_missing_array() {
        let found = for_each_in_array::<Item, _>(br#"{"other":[]}"#, "words", |_| Ok(())).unwrap();
        assert!(!found);
    }

    #[test]
    fn stops_on_callback_error() {
        let json = br#"{"words":[{"id":1},{"id":2}]}"#;
        let mut seen = 0;
        let res = for_each_in_array::<Item, _>(json, "words", |_| {
            seen += 1;
            anyhow::bail!("dừng")
        });
        assert!(res.is_err());
        assert_eq!(seen, 1);
    }
}
