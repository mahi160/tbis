//! Track language codes. Containers, mpv and the server name one language in different
//! ways: ISO 639-1 (`cs`), or either form of 639-2 (`cze`, `ces`).

/// Languages a track can carry: canonical code (ISO 639-2/B, as most containers tag
/// tracks), the label of those Settings offers, and the other codes the same language
/// turns up as.
pub const LANGUAGES: &[(&str, Option<&str>, &[&str])] = &[
    ("eng", Some("English"), &["en"]),
    ("jpn", Some("Japanese"), &["ja"]),
    ("spa", Some("Spanish"), &["es"]),
    ("fre", Some("French"), &["fra", "fr"]),
    ("ger", Some("German"), &["deu", "de"]),
    ("ita", Some("Italian"), &["it"]),
    ("por", Some("Portuguese"), &["pt"]),
    ("rus", Some("Russian"), &["ru"]),
    ("kor", Some("Korean"), &["ko"]),
    ("chi", Some("Chinese"), &["zho", "zh"]),
    ("hin", Some("Hindi"), &["hi"]),
    ("ben", Some("Bengali"), &["bn"]),
    ("ara", Some("Arabic"), &["ar"]),
    ("alb", None, &["sqi", "sq"]),
    ("arm", None, &["hye", "hy"]),
    ("baq", None, &["eus", "eu"]),
    ("bul", None, &["bg"]),
    ("bur", None, &["mya", "my"]),
    ("cat", None, &["ca"]),
    ("cze", None, &["ces", "cs"]),
    ("dan", None, &["da"]),
    ("dut", None, &["nld", "nl"]),
    ("est", None, &["et"]),
    ("fin", None, &["fi"]),
    ("geo", None, &["kat", "ka"]),
    ("gre", None, &["ell", "el"]),
    ("guj", None, &["gu"]),
    ("heb", None, &["he"]),
    ("hrv", None, &["hr"]),
    ("hun", None, &["hu"]),
    ("ice", None, &["isl", "is"]),
    ("ind", None, &["id"]),
    ("kan", None, &["kn"]),
    ("lav", None, &["lv"]),
    ("lit", None, &["lt"]),
    ("mac", None, &["mkd", "mk"]),
    ("mal", None, &["ml"]),
    ("mao", None, &["mri", "mi"]),
    ("mar", None, &["mr"]),
    ("may", None, &["msa", "ms"]),
    ("nor", None, &["no"]),
    ("pan", None, &["pa"]),
    ("per", None, &["fas", "fa"]),
    ("pol", None, &["pl"]),
    ("rum", None, &["ron", "ro"]),
    ("slo", None, &["slk", "sk"]),
    ("slv", None, &["sl"]),
    ("srp", None, &["sr"]),
    ("swe", None, &["sv"]),
    ("tam", None, &["ta"]),
    ("tel", None, &["te"]),
    ("tha", None, &["th"]),
    ("tib", None, &["bod", "bo"]),
    ("tur", None, &["tr"]),
    ("ukr", None, &["uk"]),
    ("urd", None, &["ur"]),
    ("vie", None, &["vi"]),
    ("wel", None, &["cym", "cy"]),
];

/// Whether two track language codes name the same language (`eng` = `en`, `ces` = `cs`).
pub fn same_language(a: &str, b: &str) -> bool {
    let canonical = |code: &str| {
        let code = code.to_ascii_lowercase();
        LANGUAGES
            .iter()
            .find(|(c, _, aliases)| *c == code || aliases.contains(&code.as_str()))
            .map_or(code, |(c, _, _)| (*c).to_owned())
    };
    canonical(a) == canonical(b)
}

#[cfg(test)]
mod tests {
    use super::same_language;

    #[test]
    fn language_codes_match_across_forms() {
        assert!(same_language("eng", "en"));
        assert!(same_language("FRA", "fre"));
        assert!(same_language("ger", "de"));
        assert!(!same_language("eng", "jpn"));
        // not offered in Settings, still one language
        assert!(same_language("ces", "cs"));
        assert!(same_language("cze", "CES"));
        assert!(!same_language("cze", "slo"));
        assert!(same_language("xyz", "XYZ"), "unknown codes compare as-is");
    }
}
