//! kebab-case ファイル名 ↔ PascalCase クラス名。

/// `sum-service` → `SumService`
pub fn kebab_stem_to_class(stem: &str) -> String {
    stem.split('-')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first
                    .to_uppercase()
                    .chain(chars.flat_map(|c| c.to_lowercase()))
                    .collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebab_to_pascal() {
        assert_eq!(kebab_stem_to_class("sum-service"), "SumService");
        assert_eq!(kebab_stem_to_class("app"), "App");
    }
}