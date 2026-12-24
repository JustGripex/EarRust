//! What every table and every line of the list has to fulfil.

use std::collections::BTreeSet;

use super::*;

/// More lines than [`LANGUAGES`] has, to try out the look-ups. All with the
/// same texts.
fn many() -> Vec<Translation> {
    let rows: [(&'static str, &'static [u16]); 14] = [
        ("en", &[0x09]),
        ("de", &[0x07]),
        ("es", &[0x0a]),
        ("fr", &[0x0c]),
        ("pt-BR", &[0x16]),
        ("tr", &[0x1f]),
        ("ru", &[0x19]),
        ("uk", &[0x22]),
        ("ja", &[0x11]),
        ("ko", &[0x12]),
        ("zh-CN", &[0x04]),
        ("zh-TW", &[0x0404, 0x0c04, 0x1404, 0x7c04]),
        ("ar", &[0x01]),
        ("he", &[0x0d]),
    ];
    rows.map(|(tag, langids)| Translation {
        tag,
        name: tag,
        langids,
        font: None,
        strings: Strings::english(),
    })
    .into()
}

/// Everything in braces, sorted. Fails if there is half a pair of them.
fn placeholders(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(['{', '}']) {
        let end = rest[start..].find('}').expect("a closing brace") + start;
        found.push(&rest[start..=end]);
        rest = &rest[end + 1..];
    }
    found.sort_unstable();
    found
}

/// Runs `check` on every text next to the English one.
fn each_text(check: impl Fn(&str, &'static str, &'static str)) {
    for language in LANGUAGES {
        let english = Strings::english().fields();
        for ((field, text), (_, original)) in language.strings.fields().into_iter().zip(english) {
            check(&format!("{language:?}.{field}"), text, original);
        }
    }
}

#[test]
fn no_text_is_missing() {
    each_text(|field, text, _| {
        assert!(!text.is_empty(), "{field}");
        // Also covers a text that is nothing but space.
        assert_eq!(text.trim(), text, "{field} has space around it");
    });
}

#[test]
fn placeholders_survive_the_translation() {
    each_text(|field, text, original| {
        let found = placeholders(text);
        assert_eq!(found, placeholders(original), "{field}");
        for placeholder in found {
            let is_known = ["{}", "{backup}", "{program}"].contains(&placeholder);
            assert!(is_known, "{field}: {placeholder}");
        }
    });
}

/// A step per line in the instructions, and a single line everywhere else.
#[test]
fn lines_are_broken_where_the_english_ones_are() {
    each_text(|field, text, original| {
        let count = |text: &str| text.split('\n').count();
        assert_eq!(count(text), count(original), "{field}");
        assert!(!text.contains(['\r', '\t']), "{field}");
        for line in text.split('\n') {
            assert_eq!(line.trim(), line, "{field} has space around a line");
        }
    });
    let steps = Strings::english().show_backup.split('\n').count();
    assert_eq!(steps, 2, "one for each thing to do");
}

#[test]
fn an_ellipsis_is_one_character() {
    each_text(|field, text, original| {
        assert!(!text.contains(".."), "{field}: {text}");
        assert_eq!(text.contains('…'), original.contains('…'), "{field}");
    });
}

/// Single words and short forms can well be the same in two languages, but not
/// a whole sentence.
#[test]
fn no_sentence_was_left_in_english() {
    for language in LANGUAGES.iter().filter(|it| it.tag != "en") {
        let english = Strings::english().fields();
        for ((field, text), (_, original)) in language.strings.fields().into_iter().zip(english) {
            let is_sentence = original.split_whitespace().count() >= 3;
            assert!(!is_sentence || text != original, "{language:?}.{field}");
        }
    }
}

#[test]
fn a_decimal_mark_is_a_point_or_a_comma() {
    for language in LANGUAGES {
        let mark = language.strings.decimal_mark;
        assert!([".", ","].contains(&mark), "{language:?}: {mark}");
    }
}

#[test]
fn the_list_has_every_language_once() {
    let unique = |texts: Vec<String>| texts.iter().collect::<BTreeSet<_>>().len();
    let tags = LANGUAGES.iter().map(|it| it.tag.to_ascii_lowercase());
    assert_eq!(unique(tags.collect()), LANGUAGES.len());
    let names = LANGUAGES.iter().map(|it| it.name.to_lowercase());
    assert_eq!(unique(names.collect()), LANGUAGES.len());
    for (index, language) in LANGUAGES.iter().enumerate() {
        let (tag, name) = (language.tag, language.name);
        assert!(!name.is_empty() && name.trim() == name, "{tag}");
        assert_ne!(tag, "system", "means something else in the settings");
        // As in `en` or `pt-BR`.
        let (own, region) = tag.split_once('-').unwrap_or((tag, "XX"));
        assert!(own.len() == 2 && own.chars().all(|c| c.is_ascii_lowercase()));
        assert!(region.len() == 2 && region.chars().all(|c| c.is_ascii_uppercase()));
        // The same table twice is a line that was copied and not finished.
        for other in &LANGUAGES[..index] {
            assert!(!std::ptr::eq(language.strings, other.strings), "{tag}");
        }
    }
    assert_eq!(LANGUAGES[0].tag, "en", "the fallback");
}

#[test]
fn tags_that_are_out_in_the_world_stay() {
    for (tag, strings) in [("en", Strings::english()), ("tr", Strings::turkish())] {
        let language = LANGUAGES.iter().find(|it| it.tag == tag).expect("listed");
        assert!(std::ptr::eq(language.strings, strings), "{tag}");
    }
}

/// A name that no font has would go unnoticed: Windows then picks one itself.
#[test]
fn only_languages_that_segoe_ui_cannot_write_have_a_font() {
    for language in LANGUAGES {
        let font = match language.tag {
            "ja" => Some("Yu Gothic UI"),
            "ko" => Some("Malgun Gothic"),
            "zh-CN" => Some("Microsoft YaHei UI"),
            "zh-TW" => Some("Microsoft JhengHei UI"),
            _ => None,
        };
        assert_eq!(language.font, font, "{language:?}");
    }
}

#[test]
fn every_id_leads_to_its_own_language() {
    let many = many();
    for languages in [LANGUAGES, many.as_slice()] {
        for language in languages {
            assert!(!language.langids.is_empty(), "{language:?}");
            for langid in language.langids {
                assert_eq!(by_langid(languages, *langid), language, "{langid:#06x}");
            }
        }
    }
}

#[test]
fn picks_the_table_from_the_language_id() {
    for (langid, table) in [
        (0x041f, Strings::turkish()), // tr-TR
        (0x0409, Strings::english()), // en-US
        (0x0809, Strings::english()), // en-GB
        (0x0000, Strings::english()), // nothing Windows would say
        (0x1000, Strings::english()), // a language without an id of its own
    ] {
        assert!(std::ptr::eq(Translation::for_langid(langid).strings, table));
    }
}

#[test]
fn regions_count_where_there_are_several_tables() {
    let many = many();
    for (langid, tag) in [
        (0x0804, "zh-CN"),
        (0x1004, "zh-CN"), // Singapore
        (0x0404, "zh-TW"),
        (0x0c04, "zh-TW"), // Hong Kong
        (0x1404, "zh-TW"), // Macao
        (0x0416, "pt-BR"),
        (0x0816, "pt-BR"), // Portugal
        (0x0c0a, "es"),
        (0x080a, "es"), // Mexico
        (0x040c, "fr"),
        (0x0c0c, "fr"), // Canada
        (0x0407, "de"),
        (0x0807, "de"), // Switzerland
        (0x0422, "uk"),
        (0x0419, "ru"),
        (0x0411, "ja"),
        (0x0412, "ko"),
        (0x0401, "ar"),
        (0x3801, "ar"), // United Arab Emirates
        (0x040d, "he"),
        (0x0423, "en"), // Belarusian, next to Ukrainian
        (0x0413, "en"), // Dutch
    ] {
        assert_eq!(by_langid(&many, langid).tag, tag, "{langid:#06x}");
    }
}

#[test]
fn picks_the_table_from_a_tag() {
    let strings = |tag| Translation::for_tag(tag).map(|language| language.strings);
    for tag in ["tr", "TR", "tr-TR", "tr_TR"] {
        assert_eq!(strings(tag), Some(Strings::turkish()), "{tag}");
    }
    for tag in ["EN", "en-US", "en_GB"] {
        assert_eq!(strings(tag), Some(Strings::english()), "{tag}");
    }
    for tag in ["xx", "", "-", "english", "system"] {
        assert_eq!(strings(tag), None, "{tag}");
    }
    for language in LANGUAGES {
        assert_eq!(Translation::for_tag(language.tag), Some(language));
    }
}

#[test]
fn a_tag_that_could_mean_two_tables_means_none() {
    let many = many();
    let tag = |tag| by_tag(&many, tag).map(|language| language.tag);
    for (given, expected) in [
        ("zh-CN", Some("zh-CN")),
        ("zh_tw", Some("zh-TW")),
        ("zh", None),
        ("zh-HK", None),
        ("pt", Some("pt-BR")),
        ("pt-PT", Some("pt-BR")),
        ("de-AT", Some("de")),
    ] {
        assert_eq!(tag(given), expected, "{given}");
    }
}

#[test]
fn amounts_of_data_follow_the_language() {
    const MIB: u64 = 1024 * 1024;
    for (bytes, english, turkish) in [
        (0, "0 KB", "0 KB"),
        (1, "1 KB", "1 KB"),
        (300 * 1024, "300 KB", "300 KB"),
        (MIB, "1.0 MB", "1,0 MB"),
        (MIB * 21 / 4, "5.2 MB", "5,2 MB"),
        (MIB * 105, "105.0 MB", "105,0 MB"),
    ] {
        assert_eq!(Strings::english().data_size(bytes), english);
        assert_eq!(Strings::turkish().data_size(bytes), turkish);
    }
}
