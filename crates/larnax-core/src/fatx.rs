//! FATX, the Xbox's file system: names of up to 42 characters, from a
//! limited set of ASCII. Anything copied to an Xbox gets a name it can store.

use std::collections::HashSet;

/// The longest name FATX stores.
pub const MAX_NAME: usize = 42;

/// The largest file FATX stores: 4 GiB less one byte.
pub const MAX_FILE: u64 = 0xFFFF_FFFF;

/// Characters FATX can't store, besides control characters and non-ASCII.
const FORBIDDEN: &str = "\"*+,/:;<=>?\\|";

pub fn valid_char(c: char) -> bool {
    c.is_ascii() && !c.is_ascii_control() && !FORBIDDEN.contains(c)
}

/// Why `name` can't be stored as it is, if it can't.
pub fn problem(name: &str) -> Option<String> {
    let bad: String = {
        let mut seen = Vec::new();
        for c in name.chars().filter(|c| !valid_char(*c)) {
            if !seen.contains(&c) {
                seen.push(c);
            }
        }
        seen.into_iter().collect()
    };
    let len = name.chars().count();
    match (len > MAX_NAME, bad.is_empty()) {
        (false, true) => None,
        (true, true) => Some(format!("{len} characters, FATX allows {MAX_NAME}")),
        (false, false) => Some(format!("FATX can't store {bad:?}")),
        (true, false) => Some(format!(
            "{len} characters (FATX allows {MAX_NAME}) and FATX can't store {bad:?}"
        )),
    }
}

/// Plain letters for the accented ones common in game and file names
/// ("é" is "e"). `None` for anything else.
fn plain_letters(c: char) -> Option<&'static str> {
    Some(match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'Æ' => "AE",
        'æ' => "ae",
        'Ç' | 'Ć' | 'Č' => "C",
        'ç' | 'ć' | 'č' => "c",
        'Ď' | 'Ð' => "D",
        'ď' | 'đ' => "d",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => "E",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' => "I",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => "i",
        'Ł' => "L",
        'ł' => "l",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ñ' | 'ń' | 'ň' => "n",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Œ' => "OE",
        'œ' => "oe",
        'Ř' => "R",
        'ř' => "r",
        'Ś' | 'Š' | 'Ş' => "S",
        'ś' | 'š' | 'ş' => "s",
        'ß' => "ss",
        'Ť' | 'Ţ' => "T",
        'ť' | 'ţ' => "t",
        'Þ' => "Th",
        'þ' => "th",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'Ý' | 'Ÿ' => "Y",
        'ý' | 'ÿ' => "y",
        'Ź' | 'Ž' | 'Ż' => "Z",
        'ź' | 'ž' | 'ż' => "z",
        _ => return None,
    })
}

/// A name FATX can store: accented letters lose their accents, other bad
/// characters become `_`, and a long name is cut down, keeping its extension.
pub fn name(name: &str) -> String {
    let mut cleaned = String::with_capacity(name.len());
    for c in name.chars() {
        if valid_char(c) {
            cleaned.push(c);
        } else if let Some(plain) = plain_letters(c) {
            cleaned.push_str(plain);
        } else {
            cleaned.push('_');
        }
    }
    let cleaned = cleaned.trim_end_matches([' ', '.']);
    let cleaned = if cleaned.is_empty() { "_" } else { cleaned };
    fit(cleaned, "")
}

/// `name`, cut so that `name + suffix` fits, with the extension kept after
/// the suffix ("long_name~1.zip").
fn fit(name: &str, suffix: &str) -> String {
    // All ASCII by now, so byte indexes are character indexes.
    let (base, ext) = match name.rfind('.') {
        // An extension worth keeping: short, and not the whole name.
        Some(dot) if dot > 0 && name.len() - dot <= 10 => name.split_at(dot),
        _ => (name, ""),
    };
    if base.len() + suffix.len() + ext.len() <= MAX_NAME {
        return format!("{base}{suffix}{ext}");
    }
    let room = MAX_NAME.saturating_sub(suffix.len() + ext.len()).max(1);
    let base = base[..room.min(base.len())].trim_end_matches([' ', '.']);
    let base = if base.is_empty() { "_" } else { base };
    format!("{base}{suffix}{ext}")
}

/// Like [`name`], and different (ignoring case, as FATX does) from every
/// name in `taken`, which it is added to.
pub fn unique_name(original: &str, taken: &mut HashSet<String>) -> String {
    let first = name(original);
    let mut candidate = first.clone();
    let mut n = 1;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = fit(&first, &format!("~{n}"));
        n += 1;
    }
    taken.insert(candidate.to_lowercase());
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_clean_names_stay() {
        assert_eq!(name("default.xbe"), "default.xbe");
        assert_eq!(problem("default.xbe"), None);
    }

    #[test]
    fn long_names_keep_their_extension() {
        let long = "homebrew_media_player_final_release_build_2026.zip";
        let short = name(long);
        assert_eq!(short.len(), MAX_NAME);
        assert!(short.ends_with(".zip"));
        assert!(short.starts_with("homebrew_media_player"));
        assert!(problem(long).unwrap().contains("50 characters"));
    }

    #[test]
    fn bad_characters_are_replaced() {
        assert_eq!(name("Game: Part 2?.iso"), "Game_ Part 2_.iso");
        assert_eq!(name("café+.txt"), "cafe_.txt");
        assert_eq!(name("Pokémon Stadion Größe.iso"), "Pokemon Stadion Grosse.iso");
        assert_eq!(name("日本語.iso"), "___.iso");
        assert!(problem("a:b").unwrap().contains(':'));
    }

    #[test]
    fn a_long_extension_is_just_cut() {
        let n = name(&format!("{}.verylongextension", "x".repeat(40)));
        assert_eq!(n.len(), MAX_NAME);
    }

    #[test]
    fn names_that_collide_get_numbered() {
        let mut taken = HashSet::new();
        let a = "a".repeat(50) + ".zip";
        let b = "a".repeat(50) + "-other.zip";
        let first = unique_name(&a, &mut taken);
        let second = unique_name(&b, &mut taken);
        assert_ne!(first.to_lowercase(), second.to_lowercase());
        assert!(second.ends_with("~1.zip"), "{second}");
        assert_eq!(second.len(), MAX_NAME);
        // FATX ignores case.
        assert_eq!(unique_name("README", &mut taken), "README");
        assert_eq!(unique_name("readme", &mut taken), "readme~1");
    }
}
