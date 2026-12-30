#[derive(Debug, PartialEq, Eq)]
pub struct Correction {
    pub original: String,
    pub replacement: String,
    pub suffix: String,
}

pub fn completed_word(before_caret: &str) -> Option<Correction> {
    use harper_core::spell::{suggest_correct_spelling_str, Dictionary, FstDictionary};
    let end = before_caret.trim_end_matches([' ', '.', ',', ';', ':', '!', '?']);
    let suffix = &before_caret[end.len()..];
    if suffix.is_empty() || suffix.len() > 3 {
        return None;
    }
    let word = end.rsplit(char::is_whitespace).next()?;
    if word.len() < 3 || word.len() > 28 || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let lower = word.to_ascii_lowercase();
    let title_case = word.chars().skip(1).all(|c| c.is_ascii_lowercase());
    let upper_case = word.bytes().all(|b| b.is_ascii_uppercase());
    if !title_case && !upper_case {
        return None;
    }
    let dictionary = FstDictionary::curated();
    if dictionary.contains_word_str(&lower) {
        return None;
    }
    let known = COMMON
        .iter()
        .find(|(typo, _)| *typo == lower)
        .map(|(_, fixed)| (*fixed).to_owned());
    let replacement = known.or_else(|| {
        // Only unambiguous one-edit candidates for longer, lower-case words.
        // Names, abbreviations and plausible alternatives stay untouched.
        if word != lower || word.len() < 6 {
            return None;
        }
        let mut candidates = suggest_correct_spelling_str(&lower, 200, 1, &dictionary);
        candidates.retain(|s| s.bytes().all(|b| b.is_ascii_lowercase()));
        candidates.sort();
        candidates.dedup();
        (candidates.len() == 1).then(|| candidates.remove(0))
    })?;
    if !dictionary.contains_word_str(&replacement) {
        return None;
    }
    let replacement = if upper_case {
        replacement.to_ascii_uppercase()
    } else if word.as_bytes()[0].is_ascii_uppercase() {
        let mut s = replacement;
        s[..1].make_ascii_uppercase();
        s
    } else {
        replacement
    };
    Some(Correction {
        original: word.into(),
        replacement,
        suffix: suffix.into(),
    })
}

const COMMON: &[(&str, &str)] = &[
    ("teh", "the"),
    ("hte", "the"),
    ("adn", "and"),
    ("nad", "and"),
    ("taht", "that"),
    ("thta", "that"),
    ("thsi", "this"),
    ("tihs", "this"),
    ("jsut", "just"),
    ("jstu", "just"),
    ("wiht", "with"),
    ("wih", "with"),
    ("whcih", "which"),
    ("whihc", "which"),
    ("becuase", "because"),
    ("beacuse", "because"),
    ("becasue", "because"),
    ("becase", "because"),
    ("recieve", "receive"),
    ("recieved", "received"),
    ("recieving", "receiving"),
    ("beleive", "believe"),
    ("belive", "believe"),
    ("freind", "friend"),
    ("freinds", "friends"),
    ("wierd", "weird"),
    ("definately", "definitely"),
    ("definatly", "definitely"),
    ("definetly", "definitely"),
    ("seperate", "separate"),
    ("seperately", "separately"),
    ("occured", "occurred"),
    ("occurence", "occurrence"),
    ("untill", "until"),
    ("tommorow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("tommorrow", "tomorrow"),
    ("yestarday", "yesterday"),
    ("accomodate", "accommodate"),
    ("accomodation", "accommodation"),
    ("neccessary", "necessary"),
    ("necesary", "necessary"),
    ("enviroment", "environment"),
    ("goverment", "government"),
    ("immediatly", "immediately"),
    ("sucess", "success"),
    ("succesful", "successful"),
    ("sucessful", "successful"),
    ("agian", "again"),
    ("abotu", "about"),
    ("abuot", "about"),
    ("alot", "a lot"),
    ("thier", "their"),
    ("acheive", "achieve"),
    ("acheived", "achieved"),
    ("adress", "address"),
    ("addres", "address"),
    ("langauge", "language"),
    ("languge", "language"),
    ("probaly", "probably"),
    ("probbaly", "probably"),
    ("realy", "really"),
    ("reallly", "really"),
    ("realyl", "really"),
    ("mesage", "message"),
    ("messaeg", "message"),
    ("systme", "system"),
    ("sytem", "system"),
    ("ssytem", "system"),
    ("sytsem", "system"),
    ("corrections", "corrections"),
    ("correcttions", "corrections"),
    ("correcttion", "correction"),
    ("correciton", "correction"),
    ("speling", "spelling"),
    ("spellling", "spelling"),
    ("wroking", "working"),
    ("workign", "working"),
    ("woudl", "would"),
    ("coudl", "could"),
    ("shoudl", "should"),
    ("shoud", "should"),
    ("doesnt", "doesn't"),
    ("dont", "don't"),
    ("isnt", "isn't"),
    ("wasnt", "wasn't"),
    ("wont", "won't"),
    ("havent", "haven't"),
    ("hasnt", "hasn't"),
    ("didnt", "didn't"),
    ("youre", "you're"),
    ("theyre", "they're"),
    ("ive", "I've"),
];

pub fn completion_added(previous: &str, current: &str) -> bool {
    let Some(added) = current.strip_prefix(previous) else {
        return false;
    };
    !previous.is_empty()
        && !added.is_empty()
        && added.len() <= 3
        && added
            .chars()
            .all(|c| matches!(c, ' ' | '.' | ',' | ';' | ':' | '!' | '?'))
        && previous.ends_with(|c: char| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixes_common_typos_after_a_delimiter() {
        let c = completed_word("I recieved ").unwrap();
        assert_eq!(c.original, "recieved");
        assert_eq!(c.replacement, "received");
        assert_eq!(c.suffix, " ");
        assert_eq!(completed_word("teh,").unwrap().replacement, "the");
        assert_eq!(completed_word("a ssytem ").unwrap().replacement, "system");
    }

    #[test]
    fn preserves_casing() {
        assert_eq!(completed_word("Teh ").unwrap().replacement, "The");
        assert_eq!(completed_word("RECIEVED ").unwrap().replacement, "RECEIVED");
    }

    #[test]
    fn leaves_incomplete_correct_ambiguous_and_code_words_alone() {
        for text in [
            "recieved",
            "the ",
            "hello ",
            "Natirar ",
            "foo_bar ",
            "user@teh.com ",
            "https://teh ",
            "a1teh ",
            "tEh ",
            "teh/",
            "teh\n",
            " ",
        ] {
            assert_eq!(completed_word(text), None, "{text}");
        }
    }

    #[test]
    fn keeps_unicode_prefix_and_punctuation() {
        let c = completed_word("🙂 I recieved. ").unwrap();
        assert_eq!(c.replacement, "received");
        assert_eq!(c.suffix, ". ");
    }

    #[test]
    fn only_a_new_word_boundary_triggers_correction() {
        assert!(completion_added("teh", "teh "));
        assert!(completion_added("recieved", "recieved. "));
        for (before, after) in [
            ("", "teh "),
            ("hello ", "hello recieved "),
            ("teh ", "teh "),
            ("other", "teh "),
            ("teh", "teh\n"),
        ] {
            assert!(!completion_added(before, after), "{before:?} => {after:?}");
        }
    }
}
