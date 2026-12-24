//! Track language codes. Containers, mpv and the server name one language in different
//! ways: ISO 639-1 (`cs`), or either form of 639-2 (`cze`, `ces`).

/// Languages offered in Settings: canonical code (ISO 639-2/B, as most containers
/// tag tracks), label, and the other codes the same language turns up as.
pub const OFFERED: &[(&str, &str, &[&str])] = &[
    ("eng", "English", &["en"]),
    ("jpn", "Japanese", &["ja"]),
    ("spa", "Spanish", &["es"]),
    ("fre", "French", &["fra", "fr"]),
    ("ger", "German", &["deu", "de"]),
    ("ita", "Italian", &["it"]),
    ("por", "Portuguese", &["pt"]),
    ("rus", "Russian", &["ru"]),
    ("kor", "Korean", &["ko"]),
    ("chi", "Chinese", &["zho", "zh"]),
    ("hin", "Hindi", &["hi"]),
    ("ben", "Bengali", &["bn"]),
    ("ara", "Arabic", &["ar"]),
];

/// Codes for languages a track can carry that Settings does not offer; the first of
/// each is canonical.
const OTHERS: &[&[&str]] = &[
    &["alb", "sqi", "sq"],
    &["arm", "hye", "hy"],
    &["baq", "eus", "eu"],
    &["bul", "bg"],
    &["bur", "mya", "my"],
    &["cat", "ca"],
    &["cze", "ces", "cs"],
    &["dan", "da"],
    &["dut", "nld", "nl"],
    &["est", "et"],
    &["fin", "fi"],
    &["geo", "kat", "ka"],
    &["gre", "ell", "el"],
    &["guj", "gu"],
    &["heb", "he"],
    &["hrv", "hr"],
    &["hun", "hu"],
    &["ice", "isl", "is"],
    &["ind", "id"],
    &["kan", "kn"],
    &["lav", "lv"],
    &["lit", "lt"],
    &["mac", "mkd", "mk"],
    &["mal", "ml"],
    &["mao", "mri", "mi"],
    &["mar", "mr"],
    &["may", "msa", "ms"],
    &["nor", "no"],
    &["pan", "pa"],
    &["per", "fas", "fa"],
    &["pol", "pl"],
    &["rum", "ron", "ro"],
    &["slo", "slk", "sk"],
    &["slv", "sl"],
    &["srp", "sr"],
    &["swe", "sv"],
    &["tam", "ta"],
    &["tel", "te"],
    &["tha", "th"],
    &["tib", "bod", "bo"],
    &["tur", "tr"],
    &["ukr", "uk"],
    &["urd", "ur"],
    &["vie", "vi"],
    &["wel", "cym", "cy"],
];

/// Whether two track language codes name the same language (`eng` = `en`, `ces` = `cs`).
pub fn same_language(a: &str, b: &str) -> bool {
    let canonical = |code: &str| {
        let code = code.to_ascii_lowercase();
        let offered = OFFERED
            .iter()
            .find(|(c, _, aliases)| *c == code || aliases.contains(&code.as_str()))
            .map(|(c, _, _)| *c);
        let other = || {
            OTHERS
                .iter()
                .find(|codes| codes.contains(&code.as_str()))
                .map(|codes| codes[0])
        };
        offered.or_else(other).map_or(code, str::to_owned)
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
