// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! The person's language and region: what the Pilot app tells pilotd
//! (`SetLocale`, from the app's own locale, which follows Settings >
//! Language), else pilotd's environment (`LC_ALL`, `LC_MESSAGES`, `LANG`),
//! else English. It decides the language Pilot is asked to answer in and
//! the language of place names and dates.

use std::sync::{LazyLock, RwLock};

/// A POSIX or Qt locale name, parsed: "de_DE.UTF-8" -> de, DE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    /// ISO 639 language, lower case ("de", "fi", "nb").
    pub language: String,
    /// ISO 3166 region, upper case ("DE"), or empty.
    pub region: String,
}

impl Default for Locale {
    fn default() -> Locale {
        Locale {
            language: "en".into(),
            region: String::new(),
        }
    }
}

impl Locale {
    /// `de_DE.UTF-8`, `de-DE`, `fi_FI@euro`, `sv`. None for `C`, `POSIX`
    /// and anything that is not a language.
    pub fn parse(name: &str) -> Option<Locale> {
        let base = name.split(['.', '@']).next()?.trim();
        let mut parts = base.split(['_', '-']);
        let language = parts.next()?.to_ascii_lowercase();
        if !(2..=3).contains(&language.len())
            || !language.chars().all(|c| c.is_ascii_lowercase())
            || language == "c"
        {
            return None;
        }
        let region = parts
            .next()
            .filter(|r| r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic()))
            .map_or_default(str::to_ascii_uppercase);
        Some(Locale { language, region })
    }

    /// The first usable locale in `LC_ALL`, `LC_MESSAGES`, `LANG`.
    pub fn from_env() -> Option<Locale> {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find_map(|v| Locale::parse(&v))
    }

    pub fn is_english(&self) -> bool {
        self.language == "en"
    }

    /// The language's English name, for the model ("German"); None for a
    /// language not listed (the model is then told the code).
    pub fn language_name(&self) -> Option<&'static str> {
        Some(match self.language.as_str() {
            "en" => "English",
            "de" => "German",
            "fr" => "French",
            "es" => "Spanish",
            "it" => "Italian",
            "pt" => "Portuguese",
            "nl" => "Dutch",
            "sv" => "Swedish",
            "fi" => "Finnish",
            "nb" | "no" | "nn" => "Norwegian",
            "da" => "Danish",
            "pl" => "Polish",
            "cs" => "Czech",
            "sk" => "Slovak",
            "hu" => "Hungarian",
            "et" => "Estonian",
            "lv" => "Latvian",
            "lt" => "Lithuanian",
            "ru" => "Russian",
            "uk" => "Ukrainian",
            "el" => "Greek",
            "tr" => "Turkish",
            "ro" => "Romanian",
            "hr" => "Croatian",
            "sl" => "Slovenian",
            "ca" => "Catalan",
            "ga" => "Irish",
            "zh" => "Chinese",
            "ja" => "Japanese",
            "ar" => "Arabic",
            _ => return None,
        })
    }

    /// The language for a web service's `language=` parameter ("de"; the
    /// Norwegian variants as "nb").
    pub fn service_language(&self) -> &str {
        match self.language.as_str() {
            "no" | "nn" => "nb",
            l => l,
        }
    }
}

fn slot() -> &'static RwLock<Option<Locale>> {
    static S: RwLock<Option<Locale>> = RwLock::new(None);
    &S
}

/// The locale the app reported (`SetLocale`). False if `name` is not one.
pub fn set(name: &str) -> bool {
    let Some(l) = Locale::parse(name) else {
        return false;
    };
    if let Ok(mut s) = slot().write() {
        *s = Some(l);
    }
    true
}

/// The person's locale now.
pub fn current() -> Locale {
    slot()
        .read()
        .ok()
        .and_then(|s| s.clone())
        .or_else(Locale::from_env)
        .unwrap_or_default()
}

/// The line of the system prompt that sets the answer's language, empty
/// for English.
pub fn prompt_line(l: &Locale) -> String {
    if l.is_english() {
        return String::new();
    }
    let name = l.language_name().map_or_else(
        || format!("the language with code {}", l.language),
        str::to_owned,
    );
    format!(
        " The phone is set to {name}: answer in {name}, unless the person writes to you in \
         another language, then answer in theirs."
    )
}

/// Told, in the message's language and in English, when a question to
/// answer in words is in a language the phone's model cannot read: LFM2.5
/// called "Dia duit" Dutch and answered Irish questions in made-up Irish.
const NOT_READ: &[(lingua::Language, &str)] = &[(
    lingua::Language::Irish,
    "Tá brón orm, níl Gaeilge ag Pilot ar an bhfón seo fós. Scríobh chugam i mBéarla, le \
     do thoil.\n(Sorry, Pilot on this phone can't read Irish yet: please write in English.)",
)];

/// The languages told apart: the phone's model's that Pilot is used in,
/// and those of `NOT_READ`.
static DETECTOR: LazyLock<lingua::LanguageDetector> = LazyLock::new(|| {
    use lingua::Language::{English, French, German, Irish, Spanish};
    lingua::LanguageDetectorBuilder::from_languages(&[English, French, German, Irish, Spanish])
        .build()
});

/// Below this, or under three words, a message is not taken for one in a
/// language the phone's model cannot read: an Irish name or place in
/// English ("call Seán Ó Briain", "directions to Dún Laoghaire") scored
/// 0.8 to 0.9 as Irish, and "Anna" alone 0.96.
const NOT_READ_FROM: f64 = 0.95;

/// What to answer, without the phone's model, to `text` in a language it
/// cannot read.
pub fn not_read_by_phone_model(text: &str) -> Option<&'static str> {
    if text.split_whitespace().count() < 3 {
        return None;
    }
    NOT_READ.iter().find_map(|(language, reply)| {
        (DETECTOR.compute_language_confidence(text, *language) >= NOT_READ_FROM).then_some(*reply)
    })
}

/// The languages the phone's model is told a message is written in.
static READ: LazyLock<lingua::LanguageDetector> = LazyLock::new(|| {
    use lingua::Language::{English, French, German, Spanish};
    lingua::LanguageDetectorBuilder::from_languages(&[English, French, German, Spanish]).build()
});

/// How sure, and how far ahead of the next language, a message's language
/// must be to be named to the model. Single words are not: "hello" scored
/// 0.49 as Spanish, "hola" 0.49 and "merci" 0.47 as Spanish too.
const WRITTEN_IN_FROM: f64 = 0.5;
const WRITTEN_IN_AHEAD: f64 = 0.25;

/// The language `text` is written in, when the detector is sure of it.
pub fn written_in(text: &str) -> Option<Locale> {
    let values = READ.compute_language_confidence_values(text);
    let (language, p) = values.first()?;
    let next = values.get(1).map_or(0.0, |(_, p)| *p);
    (*p >= WRITTEN_IN_FROM && p - next >= WRITTEN_IN_AHEAD).then(|| Locale {
        language: language.iso_code_639_1().to_string(),
        region: String::new(),
    })
}

/// The last line of a prompt the phone's model answers in words: the
/// reply's language. Told it in the middle of the prompt, LFM2.5 answered
/// in English ("hola": "Hello! How can I help you today?"); told it last,
/// by name when the detector is sure of it, in the person's.
pub fn reply_language_line(text: &str, phone: &Locale) -> String {
    match written_in(text) {
        Some(w) if w.language != phone.language => {
            let name = w.language_name().unwrap_or("their language");
            format!(" Reply in {name}.")
        }
        _ => format!(
            " Write your reply in the same language as their latest message, whatever \
             language this prompt is in.{}",
            prompt_line(phone)
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn irish_is_not_read_by_the_phone_model() {
        assert!(not_read_by_phone_model("Cad é príomhchathair na hAstráile?").is_some());
        assert!(not_read_by_phone_model(
            "Cad atá le déanamh i nGaillimh ag an deireadh seachtaine?"
        )
        .is_some());
        assert!(not_read_by_phone_model("go raibh maith agat").is_some());
        for read in [
            "hey",
            "what's the capital of Australia?",
            "Hallo, wie geht's?",
            "¿Cuál es la capital de Australia?",
            "Schalte das WLAN aus",
            "thanks, that's all",
            "Apaga el wifi y luego activa el modo avión",
            "ok",
            "Anna",
            "call Seán Ó Briain",
            "directions to Dún Laoghaire",
        ] {
            assert_eq!(not_read_by_phone_model(read), None, "{read}");
        }
    }

    #[test]
    fn the_reply_is_in_the_language_the_detector_is_sure_of() {
        let en = Locale::default();
        for (text, name) in [
            ("¿Qué hora es ahora?", "Spanish"),
            ("Quel jour sommes-nous aujourd'hui ?", "French"),
            ("Wie viel Uhr haben wir?", "German"),
        ] {
            assert_eq!(reply_language_line(text, &en), format!(" Reply in {name}."));
        }
        for text in [
            "hello",
            "hola",
            "merci",
            "Anna",
            "what time",
            "Text <CONTACT_1> I quit",
        ] {
            let line = reply_language_line(text, &en);
            assert!(
                line.contains("same language as their latest message"),
                "{text}: {line}"
            );
        }
        let de = Locale::parse("de_DE").unwrap();
        assert_eq!(
            reply_language_line("what's the weather like?", &de),
            " Reply in English."
        );
        assert!(reply_language_line("Wie viel Uhr haben wir?", &de).contains("answer in German"));
    }

    #[test]
    fn names_parse() {
        let de = Locale::parse("de_DE.UTF-8").unwrap();
        assert_eq!((de.language.as_str(), de.region.as_str()), ("de", "DE"));
        let fi = Locale::parse("fi_FI@euro").unwrap();
        assert_eq!(fi.region, "FI");
        assert_eq!(Locale::parse("sv").unwrap().region, "");
        assert_eq!(Locale::parse("en-US").unwrap().region, "US");
        assert_eq!(Locale::parse("C"), None);
        assert_eq!(Locale::parse("C.UTF-8"), None);
        assert_eq!(Locale::parse("POSIX"), None);
        assert_eq!(Locale::parse(""), None);
    }

    #[test]
    fn prompt() {
        assert_eq!(prompt_line(&Locale::parse("en_IE").unwrap()), "");
        let de = prompt_line(&Locale::parse("de_AT").unwrap());
        assert!(de.contains("answer in German"), "{de}");
        assert_eq!(Locale::parse("no_NO").unwrap().service_language(), "nb");
    }
}
