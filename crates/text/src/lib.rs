//! One text catalog for every user-visible string.
//!
//! English is the base: `strings/en.json` is embedded in the program and is
//! the authority on which keys exist. Another language is a plain
//! `key = value` file that overrides some or all of those keys; any key it
//! leaves out shows the English text and is reported once.
//!
//! Screens read text through [`t!`], which asks the catalog that the running
//! frame activated with [`activate`].

pub mod numbers;
pub mod pseudo;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

/// The English base catalog, embedded so the desktop and browser builds both
/// carry it.
pub const ENGLISH: &str = include_str!("../strings/en.json");
/// Functions whose text already goes through the catalog; see the file.
pub const CONVERTED_FNS: &str = include_str!("../strings/converted-fns.txt");
/// The Spanish catalog, the first real translation, shipped in every build.
const SPANISH_ES: &str = include_str!("../strings/es.txt");
/// The German catalog, shipped in every build.
const GERMAN_DE: &str = include_str!("../strings/de.txt");
/// The French catalog, shipped in every build.
const FRENCH_FR: &str = include_str!("../strings/fr.txt");
/// The Japanese catalog, shipped in every build.
const JAPANESE_JA: &str = include_str!("../strings/ja.txt");
/// The Brazilian Portuguese catalog, shipped in every build.
const PORTUGUESE_PT_BR: &str = include_str!("../strings/pt-BR.txt");
#[cfg(feature = "fixture")]
const FIXTURE_FR: &str = include_str!("../strings/fixture-fr.txt");
#[cfg(feature = "fixture")]
const FIXTURE_RTL: &str = include_str!("../strings/fixture-rtl.txt");
#[cfg(feature = "fixture")]
const FIXTURE_DE: &str = include_str!("../strings/fixture-de.txt");

/// Language tag meaning "follow the computer's language".
pub const SYSTEM: &str = "system";

/// A catalog line that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// One-based line number.
    pub line: usize,
    /// What is wrong with it.
    pub reason: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}

/// True for a well-formed key: lowercase letters, digits, `.`, `-`, `_`.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}

/// Read `key = value` lines. Blank lines and `#` comments are ignored. The
/// result keeps file order and keeps duplicates so a checker can report
/// them; every malformed line is returned in the error list.
pub fn parse(text: &str) -> (Vec<(String, String)>, Vec<ParseError>) {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            errors.push(ParseError {
                line: index + 1,
                reason: "expected `key = value`".into(),
            });
            continue;
        };
        let key = key.trim();
        if !valid_key(key) {
            errors.push(ParseError {
                line: index + 1,
                reason: format!("bad key `{key}`"),
            });
            continue;
        }
        entries.push((key.to_string(), value.trim().to_string()));
    }
    (entries, errors)
}

/// Read a flat `{ "key": "value" }` JSON catalog. Keeps file order and keeps
/// duplicate keys so a checker can report them; malformed JSON, non-string
/// values and bad keys are returned in the error list.
pub fn parse_json(text: &str) -> (Vec<(String, String)>, Vec<ParseError>) {
    use serde::de::{Deserializer, MapAccess, Visitor};

    struct CatalogVisitor;

    impl<'de> Visitor<'de> for CatalogVisitor {
        type Value = (Vec<(String, String)>, Vec<ParseError>);

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a JSON object mapping string keys to string values")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut entries = Vec::new();
            let mut errors = Vec::new();
            let mut index = 0usize;
            while let Some(key) = map.next_key::<String>()? {
                index += 1;
                let value = map.next_value::<serde_json::Value>()?;
                if !valid_key(&key) {
                    errors.push(ParseError {
                        line: index,
                        reason: format!("bad key `{key}`"),
                    });
                    continue;
                }
                let Some(text) = value.as_str() else {
                    errors.push(ParseError {
                        line: index,
                        reason: format!("non-string value for `{key}`"),
                    });
                    continue;
                };
                entries.push((key, text.to_string()));
            }
            Ok((entries, errors))
        }
    }

    let mut de = serde_json::Deserializer::from_str(text);
    match de.deserialize_map(CatalogVisitor) {
        Ok(result) => {
            if let Err(err) = de.end() {
                return (
                    Vec::new(),
                    vec![ParseError {
                        line: err.line().max(1),
                        reason: err.to_string(),
                    }],
                );
            }
            result
        }
        Err(err) => (
            Vec::new(),
            vec![ParseError {
                line: err.line().max(1),
                reason: err.to_string(),
            }],
        ),
    }
}

/// The `{name}` placeholders a value uses, sorted and unique.
pub fn placeholders(value: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = value;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let name = &after[..close];
        if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            found.insert(name.to_string());
        }
        rest = &after[close + 1..];
    }
    found
}

/// A language the app can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// Tag such as `en` or `de`.
    pub tag: String,
    /// The language's name in itself, from its `language.name` key.
    pub name: String,
}

/// The language files this build carries, English first. A test-only
/// fixture language is listed only with the `fixture` feature.
/// # Rules
/// - English comes first; every tag listed also resolves in `language_text`.
/// - The `name` is the language's own name, read from its `language.name`.
/// - A real translation owns its plain tag; fixtures use `qps-` pseudo tags
///   so they never collide with a shipped language.
/// # Dependencies
/// - `crates/text/strings/en.json`
/// - `crates/text/strings/es.txt`
/// - `crates/text/strings/de.txt`
/// - `crates/text/strings/fr.txt`
/// - `crates/text/strings/ja.txt`
/// - `crates/text/strings/pt-BR.txt`
/// # Do not
/// - Do not gate a real translation behind a feature; only the test
///   fixtures are optional.
pub fn shipped_languages() -> Vec<Language> {
    shipped().to_vec()
}

/// The list behind [`shipped_languages`], read from the embedded files once.
/// The Language page and the browser build ask for it on every frame, and each
/// file holds thousands of lines.
fn shipped() -> &'static [Language] {
    static SHIPPED: OnceLock<Vec<Language>> = OnceLock::new();
    SHIPPED.get_or_init(read_shipped_languages)
}

fn read_shipped_languages() -> Vec<Language> {
    let mut list = vec![
        Language {
            tag: "en".into(),
            name: language_name_json(ENGLISH),
        },
        Language {
            tag: "es".into(),
            name: language_name(SPANISH_ES),
        },
        Language {
            tag: "de".into(),
            name: language_name(GERMAN_DE),
        },
        Language {
            tag: "fr".into(),
            name: language_name(FRENCH_FR),
        },
        Language {
            tag: "ja".into(),
            name: language_name(JAPANESE_JA),
        },
        Language {
            tag: "pt-BR".into(),
            name: language_name(PORTUGUESE_PT_BR),
        },
    ];
    list.extend(fixture_languages());
    list
}

#[cfg(feature = "fixture")]
fn fixture_languages() -> Vec<Language> {
    vec![
        Language {
            tag: FIXTURE_FR_TAG.into(),
            name: language_name(FIXTURE_FR),
        },
        Language {
            tag: FIXTURE_RTL_TAG.into(),
            name: language_name(FIXTURE_RTL),
        },
        Language {
            tag: FIXTURE_DE_TAG.into(),
            name: language_name(FIXTURE_DE),
        },
    ]
}

#[cfg(not(feature = "fixture"))]
fn fixture_languages() -> Vec<Language> {
    Vec::new()
}

/// Tag of the pseudo right-to-left fixture language.
#[cfg(feature = "fixture")]
pub const FIXTURE_RTL_TAG: &str = "qps-rtl";

/// Tag of the partial French fixture, kept clear of the real `fr` catalog.
#[cfg(feature = "fixture")]
pub const FIXTURE_FR_TAG: &str = "qps-fr";

/// Tag of the partial German fixture, kept clear of the real `de` catalog.
#[cfg(feature = "fixture")]
pub const FIXTURE_DE_TAG: &str = "qps-de";

/// The way a language's text runs.
///
/// # Rules
/// Read it with [`Catalog::direction`]; this crate only reports it and
/// mirrors nothing.
///
/// # Dependencies
/// `strings/en.json` defines `language.direction`.
///
/// # Do not
/// Add a mixed or vertical value here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right (the default).
    Ltr,
    /// Right to left.
    Rtl,
}

fn language_name(text: &str) -> String {
    parse(text)
        .0
        .into_iter()
        .find(|(key, _)| key == "language.name")
        .map(|(_, value)| value)
        .unwrap_or_default()
}

fn language_name_json(text: &str) -> String {
    parse_json(text)
        .0
        .into_iter()
        .find(|(key, _)| key == "language.name")
        .map(|(_, value)| value)
        .unwrap_or_default()
}

fn language_text(tag: &str) -> Option<&'static str> {
    match tag {
        "en" => Some(ENGLISH),
        "es" => Some(SPANISH_ES),
        "de" => Some(GERMAN_DE),
        "fr" => Some(FRENCH_FR),
        "ja" => Some(JAPANESE_JA),
        "pt-BR" => Some(PORTUGUESE_PT_BR),
        #[cfg(feature = "fixture")]
        FIXTURE_FR_TAG => Some(FIXTURE_FR),
        #[cfg(feature = "fixture")]
        FIXTURE_RTL_TAG => Some(FIXTURE_RTL),
        #[cfg(feature = "fixture")]
        FIXTURE_DE_TAG => Some(FIXTURE_DE),
        _ => None,
    }
}

/// A CLDR plural category. A language uses only some of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Used by Arabic for 0.
    Zero,
    /// The singular-like form.
    One,
    /// Used by Arabic and Hebrew for 2.
    Two,
    /// Small counts in Russian, Polish and Arabic.
    Few,
    /// Large counts in Russian, Polish and Arabic.
    Many,
    /// Everything else; mandatory in every language file.
    Other,
}

impl Category {
    /// The key suffix: `one` for `cmp.count.one`.
    pub fn suffix(self) -> &'static str {
        match self {
            Category::Zero => "zero",
            Category::One => "one",
            Category::Two => "two",
            Category::Few => "few",
            Category::Many => "many",
            Category::Other => "other",
        }
    }

    /// True when `suffix` is a CLDR plural key segment (`one`, `other`, ...).
    pub fn is_suffix(suffix: &str) -> bool {
        Self::ALL.iter().any(|c| c.suffix() == suffix)
    }

    const ALL: [Category; 6] = [
        Category::Zero,
        Category::One,
        Category::Two,
        Category::Few,
        Category::Many,
        Category::Other,
    ];
}

fn primary_tag(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

/// Plural category for a whole-number `count` in language `tag`.
///
/// Follows Unicode CLDR cardinal rules (`plurals.xml`) for whole numbers
/// (`v = 0`, `i = n`). See `research-602-plural-forms.md`.
/// Tags without a rule here follow English.
///
/// # Rules
/// French and Portuguese `many` needs million-scale counts, so this app maps them to `other`.
///
/// # Dependencies
/// None.
///
/// # Do not
/// Add fractional counts or an ICU dependency for this short list.
pub fn plural_category(tag: &str, count: u64) -> Category {
    let n = count;
    let last_two = n % 100;
    let few_digit = (2..=4).contains(&(n % 10)) && !(12..=14).contains(&last_two);
    match primary_tag(tag) {
        // other only.
        "ja" | "zh" => Category::Other,
        // one: i = 0,1.
        "fr" | "pt" => {
            if n <= 1 {
                Category::One
            } else {
                Category::Other
            }
        }
        // one: n % 10 = 1 and n % 100 != 11; few: n % 10 = 2..4 and
        // n % 100 != 12..14; many: the rest of whole numbers.
        "ru" => {
            if n % 10 == 1 && last_two != 11 {
                Category::One
            } else if few_digit {
                Category::Few
            } else {
                Category::Many
            }
        }
        // one: n = 1; few: n % 10 = 2..4 and n % 100 != 12..14; many: rest.
        "pl" => {
            if n == 1 {
                Category::One
            } else if few_digit {
                Category::Few
            } else {
                Category::Many
            }
        }
        // zero: 0; one: 1; two: 2; few: n % 100 = 3..10; many: n % 100 =
        // 11..99; other: 100, 101, 102 and so on.
        "ar" => match n {
            0 => Category::Zero,
            1 => Category::One,
            2 => Category::Two,
            _ => match last_two {
                3..=10 => Category::Few,
                11..=99 => Category::Many,
                _ => Category::Other,
            },
        },
        // one: n = 1; two: n = 2.
        "he" => match n {
            1 => Category::One,
            2 => Category::Two,
            _ => Category::Other,
        },
        // en, de, es and any language without a rule here: one: n = 1.
        _ => {
            if n == 1 {
                Category::One
            } else {
                Category::Other
            }
        }
    }
}

/// User-visible text for a counted message: `{base}.{suffix}` with placeholders.
///
/// # Rules
/// `suffix` comes from [`plural_category`] for `catalog.number_tag()` and
/// `count`. Plot viewer, reference image and other screens build plurals
/// through this helper so tests can drive counts 1 and 2 without naming
/// `.one` or `.other` in the test.
///
/// # Dependencies
/// - `crates/text/strings/en.json` supplies the one and other plural suffix keys.
pub fn plural_format(catalog: &Catalog, base: &str, count: u64, args: &[(&str, &str)]) -> String {
    let suffix = plural_category(catalog.number_tag(), count).suffix();
    let key = format!("{base}.{suffix}");
    catalog.format(&key, args)
}

/// The categories a language uses, so a file can be checked against them.
/// Derived from [`plural_category`] over a spread of counts that reaches
/// every branch. `other` is always included: CLDR keeps it for fractions.
pub fn plural_categories(tag: &str) -> Vec<Category> {
    let samples = [0u64, 1, 2, 3, 5, 11, 21, 100, 101, 111];
    Category::ALL
        .into_iter()
        .filter(|c| *c == Category::Other || samples.iter().any(|n| plural_category(tag, *n) == *c))
        .collect()
}

/// True when a locale file may leave out `key` because it is a CLDR plural
/// suffix English defines as part of a `{base}.other` family and `tag` does
/// not use that category. Keys such as `assistant.run.one` stay required
/// when English has no `{base}.other` form.
///
/// # Dependencies
/// - crates/text/src/lib.rs#plural_categories
pub fn locale_may_omit_plural_key(tag: &str, key: &str, english: &[(String, String)]) -> bool {
    let Some((base, suffix)) = key.rsplit_once('.') else {
        return false;
    };
    if !Category::is_suffix(suffix) {
        return false;
    }
    let other = format!("{base}.other");
    if !english.iter().any(|(k, _)| k == &other) {
        return false;
    }
    !plural_categories(tag).iter().any(|c| c.suffix() == suffix)
}

/// Problems with the plural keys of a language file, one line each: a base
/// without `.other`, or a category the language does not use. Keys are the
/// parsed `(key, value)` pairs. Only `{base}.other` families English defines
/// are checked; dotted keys such as `assistant.run.one` are ignored.
///
/// # Rules
/// A translator adds exactly the categories the language needs.
///
/// # Dependencies
/// - crates/text/src/lib.rs#plural_categories
/// - crates/text/src/lib.rs#ENGLISH
/// - crates/text/src/lib.rs#parse_json
///
/// # Do not
/// Demand `.few` from every language.
pub fn plural_problems(tag: &str, entries: &[(String, String)]) -> Vec<String> {
    let english = parse_json(ENGLISH).0;
    let used = plural_categories(tag);
    let mut bases: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (key, _) in entries {
        if let Some((base, suffix)) = key.rsplit_once('.')
            && Category::is_suffix(suffix)
        {
            bases.entry(base).or_default().push(suffix);
        }
    }
    let mut out = Vec::new();
    for (base, suffixes) in bases {
        let other_key = format!("{base}.other");
        if !english.iter().any(|(k, _)| k == &other_key) {
            continue;
        }
        if !suffixes.contains(&"other") {
            out.push(format!("{base}: no `.other` form"));
        }
        for suffix in suffixes {
            if !used.iter().any(|c| c.suffix() == suffix) {
                out.push(format!("{base}.{suffix}: `{tag}` does not use `{suffix}`"));
            }
        }
    }
    out
}

thread_local! {
    static SYSTEM_LANGUAGE_HINT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Remember the locale the `system` tag should follow. The browser entry point
/// sets this from the navigator; the desktop entry point sets it from the
/// display language on Windows and macOS. Stories may set it instead of
/// environment variables. Stored per thread so parallel stories do not share a hint.
///
/// # Do not
/// Call from production code except those entry points and tests.
pub fn set_system_language_hint(locale: impl Into<String>) {
    SYSTEM_LANGUAGE_HINT.with(|slot| {
        *slot.borrow_mut() = Some(locale.into());
    });
}

/// Drop a hint from [`set_system_language_hint`] on this thread.
pub fn clear_system_language_hint() {
    SYSTEM_LANGUAGE_HINT.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Restores the previous hint when dropped.
pub struct SystemLanguageHintGuard {
    previous: Option<String>,
}

/// Set the hint for this scope and restore the prior hint when the guard drops.
pub fn system_language_hint_scope(locale: impl Into<String>) -> SystemLanguageHintGuard {
    let previous = SYSTEM_LANGUAGE_HINT.with(|slot| slot.borrow_mut().replace(locale.into()));
    SystemLanguageHintGuard { previous }
}

impl Drop for SystemLanguageHintGuard {
    fn drop(&mut self) {
        SYSTEM_LANGUAGE_HINT.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// Turn a platform locale answer into a hint for [`set_system_language_hint`].
/// Empty and whitespace answers become `None` so callers can keep environment
/// variables first when no display language is known.
pub fn system_language_hint_from_platform(locale: Option<&str>) -> Option<String> {
    locale
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToString::to_string)
}

/// Map a system locale such as `de_DE.UTF-8` or `de-DE` to a shipped tag, or `en`.
pub fn match_locale(locale: &str) -> String {
    let lower = locale.to_ascii_lowercase().replace('_', "-");
    for lang in shipped_languages() {
        let tag = lang.tag.to_ascii_lowercase();
        if lower == tag
            || lower.starts_with(&format!("{tag}."))
            || lower.starts_with(&format!("{tag}-"))
        {
            return lang.tag.clone();
        }
    }
    let primary: String = locale
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_lowercase();
    if shipped_languages().iter().any(|l| l.tag == primary) {
        return primary;
    }
    if primary == "pt" && shipped_languages().iter().any(|l| l.tag == "pt-BR") {
        return "pt-BR".into();
    }
    "en".into()
}

/// The language the `system` preference follows: a stored hint, then the
/// usual desktop environment variables, then English.
pub fn resolve_system_language() -> String {
    if let Some(locale) = SYSTEM_LANGUAGE_HINT.with(|slot| slot.borrow().clone()) {
        return match_locale(&locale);
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(name)
            && !value.is_empty()
        {
            return match_locale(&value);
        }
    }
    "en".into()
}

/// Loaded strings for one language over the English base.
#[derive(Debug)]
pub struct Catalog {
    tag: String,
    english: BTreeMap<String, String>,
    overrides: BTreeMap<String, String>,
    reported: Mutex<Vec<String>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::english()
    }
}

impl Catalog {
    /// The English catalog.
    pub fn english() -> Self {
        match Self::from_english_json(ENGLISH) {
            Ok(catalog) => catalog,
            Err(_) => {
                let catalog = Self {
                    tag: "en".into(),
                    english: BTreeMap::new(),
                    overrides: BTreeMap::new(),
                    reported: Mutex::new(Vec::new()),
                };
                catalog.report("en.json");
                catalog
            }
        }
    }

    /// Build the English catalog from a JSON string, rejecting malformed JSON,
    /// non-string values or bad keys instead of returning a half-empty map.
    pub fn from_english_json(text: &str) -> Result<Self, Vec<ParseError>> {
        let (entries, errors) = parse_json(text);
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            tag: "en".into(),
            english: entries.into_iter().collect(),
            overrides: BTreeMap::new(),
            reported: Mutex::new(Vec::new()),
        })
    }

    /// The catalog for a tag. `system` follows the computer; an unknown or
    /// invalid tag gives English.
    pub fn for_language(tag: &str) -> Self {
        let tag = if tag == SYSTEM {
            resolve_system_language()
        } else {
            tag.to_string()
        };
        match language_text(&tag) {
            Some(text) if tag != "en" => Self::english().with_language(&tag, text),
            _ => Self::english(),
        }
    }

    /// English with the lines of `text` laid over it. Lines with a key that
    /// English does not define are ignored, so a stale file cannot add text.
    pub fn with_language(mut self, tag: &str, text: &str) -> Self {
        self.tag = tag.to_string();
        self.overrides = parse(text)
            .0
            .into_iter()
            .filter(|(key, _)| self.english.contains_key(key) || self.english_plural_form(key))
            .collect();
        self
    }

    /// True when `key` is `{base}.{category}` and English defines
    /// `{base}.other`, so a language may add forms English lacks.
    fn english_plural_form(&self, key: &str) -> bool {
        key.rsplit_once('.').is_some_and(|(base, suffix)| {
            Category::ALL.iter().any(|c| c.suffix() == suffix)
                && self.english.contains_key(&format!("{base}.other"))
        })
    }

    /// The tag of the loaded language.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The way the loaded language runs. The `language.direction` key
    /// decides (`ltr` or `rtl`). Without one, Arabic, Hebrew, Persian and
    /// Urdu tags are right to left and the rest left to right. A value that
    /// is neither gives left to right and is reported once as
    /// `language.direction`.
    ///
    /// # Rules
    /// Reports only; no screen is mirrored from here.
    ///
    /// # Dependencies
    /// `strings/en.json` for the key.
    ///
    /// # Do not
    /// Call it per widget; read it once per frame.
    pub fn direction(&self) -> Direction {
        match self.overrides.get("language.direction").map(|v| v.trim()) {
            Some("ltr") => Direction::Ltr,
            Some("rtl") => Direction::Rtl,
            Some(_) => {
                self.report("language.direction");
                Direction::Ltr
            }
            None => {
                let primary = self.tag.split(['-', '_']).next().unwrap_or("");
                if matches!(primary, "ar" | "he" | "fa" | "ur") {
                    Direction::Rtl
                } else {
                    Direction::Ltr
                }
            }
        }
    }

    /// The loaded language tag, for the number and date functions in
    /// [`numbers`]. `en` when the tag was unknown.
    pub fn number_tag(&self) -> &str {
        &self.tag
    }

    /// Every key English defines, in sorted order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.english.keys().map(String::as_str)
    }

    /// True when English defines `key`.
    pub fn defines(&self, key: &str) -> bool {
        self.english.contains_key(key)
    }

    /// The text for a key. A key the language lacks shows the English text;
    /// a key nobody defines shows the key itself. Either is reported once.
    pub fn get(&self, key: &str) -> String {
        if let Some(value) = self.overrides.get(key) {
            return value.clone();
        }
        if self.tag != "en" || !self.english.contains_key(key) {
            self.report(key);
        }
        self.english
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// The text for a key with `{name}` placeholders filled in.
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.get(key);
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// `{base}.one` when the language treats the count as one, else
    /// `{base}.other`, with `{count}` filled in. A language may add
    /// `{base}.zero`.
    ///
    /// # Rules
    /// French and Portuguese count 0 as one (see `is_one`).
    ///
    /// # Dependencies
    /// `strings/en.json` for the `.one` and `.other` keys.
    ///
    /// # Do not
    /// Build a plural with an inline `s` in screen code.
    pub fn plural(&self, base: &str, count: u64) -> String {
        let zero = format!("{base}.zero");
        let form = if count == 0
            && (self.overrides.contains_key(&zero) || self.english.contains_key(&zero))
        {
            "zero"
        } else {
            plural_category(&self.tag, count).suffix()
        };
        let wanted = format!("{base}.{form}");
        let key = if self.overrides.contains_key(&wanted) || self.english.contains_key(&wanted) {
            wanted
        } else {
            format!("{base}.other")
        };
        self.format(&key, &[("count", &count.to_string())])
    }

    /// A length in the project's unit. `value_mm` is millimetres; `unit` is
    /// the project setting `mm`, `mil` or `inch`. Anything else reads as mm.
    ///
    /// # Rules
    /// Millimetres use three decimals with trailing zeros dropped. Mils keep
    /// at least two decimals below ten and at least one above. Inches keep at
    /// least five decimals below one hundredth and at least three above, so
    /// narrow tracks do not all read as `0.005 in`. Minimum fraction digits
    /// follow the value after rounding at the format precision, not before.
    ///
    /// # Dependencies
    /// `trim_fraction_zeros` for the numeric body.
    ///
    /// # Do not
    /// Round before converting units; the stored length is always millimetres.
    pub fn format_length(&self, value_mm: f64, unit: &str) -> String {
        let (value, key, kind) = match unit {
            "mil" => (value_mm / 0.0254, "unit.mil", "mil"),
            "inch" => (value_mm / 25.4, "unit.inch", "inch"),
            "mm" => (value_mm, "unit.mm", "mm"),
            _ => (value_mm, "unit.mm", "mm_unknown"),
        };
        let max_places = length_max_fraction_digits(kind);
        let rounded = round_length_for_display(value, max_places);
        let min_fraction = length_min_fraction_digits(kind, rounded);
        let body = trim_fraction_zeros(format!("{rounded:.max_places$}"), min_fraction);
        format!("{body} {}", self.get(key))
    }

    /// Keys asked for that the active language did not define, once each,
    /// in the order they were first asked.
    pub fn missing_keys(&self) -> Vec<String> {
        self.reported.lock().map(|r| r.clone()).unwrap_or_default()
    }

    fn report(&self, key: &str) {
        if let Ok(mut list) = self.reported.lock()
            && !list.iter().any(|k| k == key)
        {
            list.push(key.to_string());
        }
    }
}

/// Max fraction digits when formatting a length in `unit`.
fn length_max_fraction_digits(unit: &str) -> usize {
    match unit {
        "mil" | "mm" | "mm_unknown" => 3,
        "inch" => 6,
        _ => 3,
    }
}

/// Minimum fraction digits to keep after trimming, from the rounded display value.
fn length_min_fraction_digits(unit: &str, rounded_in_unit: f64) -> usize {
    match unit {
        "mil" => usize::from(rounded_in_unit.abs() < 10.0) + 1,
        "inch" => {
            if rounded_in_unit.abs() < 0.01 {
                5
            } else {
                3
            }
        }
        "mm" => 0,
        "mm_unknown" => 3,
        _ => 0,
    }
}

/// Round `value` to `places` fractional digits for length display.
fn round_length_for_display(value: f64, places: usize) -> f64 {
    let factor = 10_f64.powi(places as i32);
    (value * factor).round() / factor
}

/// Drop trailing fractional zeros, but never below `min_fraction` digits.
fn trim_fraction_zeros(mut text: String, min_fraction: usize) -> String {
    if let Some(dot) = text.find('.') {
        let floor = dot + 1 + min_fraction;
        while text.len() > floor && text.ends_with('0') {
            text.pop();
        }
        if min_fraction == 0 && text.ends_with('.') {
            text.pop();
        }
    }
    text
}

thread_local! {
    static ACTIVE: RefCell<Option<Arc<Catalog>>> = const { RefCell::new(None) };
}

/// Make `catalog` the one [`t!`] reads on this thread. The window calls this
/// at the start of every frame, so a language change shows on the next one.
pub fn activate(catalog: &Arc<Catalog>) {
    ACTIVE.with(|slot| *slot.borrow_mut() = Some(Arc::clone(catalog)));
}

/// The language tag the number and date functions use on this thread: the
/// active catalog's, or `en` when none is active.
///
/// # Rules
/// Read it where a widget formats or parses a number.
/// # Dependencies
/// [`Catalog::number_tag`].
/// # Do not
/// Call it from the io or mcp crates; machine output never localizes.
pub fn active_number_tag() -> String {
    ACTIVE.with(|slot| match slot.borrow().as_ref() {
        Some(catalog) => catalog.number_tag().to_string(),
        None => "en".to_string(),
    })
}

/// The reading direction of the active catalog, or left to right when none is active.
pub fn active_direction() -> Direction {
    ACTIVE.with(|slot| match slot.borrow().as_ref() {
        Some(catalog) => catalog.direction(),
        None => Direction::Ltr,
    })
}

/// Look up `key` in the active catalog (English when none is active).
pub fn lookup(key: &str, args: &[(&str, &str)]) -> String {
    ACTIVE.with(|slot| match slot.borrow().as_ref() {
        Some(catalog) => catalog.format(key, args),
        None => Catalog::english().format(key, args),
    })
}

/// Format a length stored in millimetres for display, using the active
/// catalog's unit labels. `unit` is the project setting `mm`, `mil` or `inch`.
pub fn format_length_mm(value_mm: f64, unit: &str) -> String {
    ACTIVE.with(|slot| match slot.borrow().as_ref() {
        Some(catalog) => catalog.format_length(value_mm, unit),
        None => Catalog::english().format_length(value_mm, unit),
    })
}

/// Factor from millimetres to the project length unit for numeric fields.
fn length_mm_to_unit_scale(unit: &str) -> f64 {
    match unit {
        "mil" => 1.0 / 0.0254,
        "inch" => 1.0 / 25.4,
        _ => 1.0,
    }
}

/// Catalog key for the short label of a project length unit.
fn length_unit_label_key(unit: &str) -> &'static str {
    match unit {
        "mil" => "unit.mil",
        "inch" => "unit.inch",
        _ => "unit.mm",
    }
}

/// Convert a length stored in millimetres to the project unit for a drag box.
///
/// # Rules
/// `unit` is the project setting `mm`, `mil` or `inch`. Anything else reads as mm.
///
/// # Dependencies
/// [`length_mm_to_unit_scale`].
///
/// # Do not
/// Round before converting; the stored value is always millimetres.
pub fn length_mm_to_project(value_mm: f64, unit: &str) -> f64 {
    value_mm * length_mm_to_unit_scale(unit)
}

/// Convert a length someone entered in the project unit back to millimetres.
///
/// # Rules
/// Same units as [`length_mm_to_project`].
pub fn length_project_to_mm(value: f64, unit: &str) -> f64 {
    value / length_mm_to_unit_scale(unit)
}

/// Leading-space suffix (` mm`, ` mil`) for a drag box in the active catalog.
pub fn length_unit_suffix(unit: &str) -> String {
    format!(" {}", lookup(length_unit_label_key(unit), &[]))
}

/// Suffix for a length-per-pixel scale (` mm/px`, ` mil/px`).
pub fn length_per_px_suffix(unit: &str) -> String {
    if unit == "mm" {
        format!(" {}", lookup("unit.mm_per_px", &[]))
    } else {
        format!(" {}/px", lookup(length_unit_label_key(unit), &[]))
    }
}

/// Inclusive drag range in the project unit when limits are stored in millimetres.
pub fn length_mm_range(min_mm: f64, max_mm: f64, unit: &str) -> std::ops::RangeInclusive<f64> {
    let scale = length_mm_to_unit_scale(unit);
    (min_mm * scale)..=(max_mm * scale)
}

/// Like [`lookup`], but `None` for a key English does not define, and
/// without reporting it. For keys that are optional by design.
pub fn lookup_known(key: &str) -> Option<String> {
    ACTIVE.with(|slot| {
        let fallback;
        let catalog = match slot.borrow().as_ref() {
            Some(catalog) => Arc::clone(catalog),
            None => {
                fallback = Arc::new(Catalog::english());
                fallback
            }
        };
        catalog.defines(key).then(|| catalog.get(key))
    })
}

/// The text for a key: `t!("menu.file")`, or with placeholders
/// `t!("menu.edit.clear_net", name = net_name)`.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::lookup($key, &[])
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::lookup($key, &[$((stringify!($name), &*($value).to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../strings/fixture-fr.txt");
    const FIXTURE_RTL: &str = include_str!("../strings/fixture-rtl.txt");

    #[test]
    fn loading_a_fixture_language_swaps_catalog_strings() {
        let english = Catalog::english();
        let french = Catalog::english().with_language("fr", FIXTURE);
        assert_eq!(english.get("menu.settings"), "Settings");
        assert_eq!(french.get("menu.settings"), "Paramètres");
        assert_eq!(french.get("menu.file"), "Fichier");
        for (key, _) in parse(FIXTURE).0 {
            assert!(
                english.keys().any(|k| k == key),
                "fixture key {key} exists in English"
            );
            assert_ne!(
                french.get(&key),
                english.get(&key),
                "the fixture really translates {key}"
            );
        }
    }

    #[test]
    fn loading_spanish_swaps_menu_labels_and_keeps_placeholders() {
        let english = Catalog::english();
        let spanish = Catalog::english().with_language("es", SPANISH_ES);
        assert_eq!(english.get("menu.file"), "File");
        assert_eq!(spanish.get("menu.file"), "Archivo");
        assert_eq!(spanish.get("menu.help"), "Ayuda");
        assert_eq!(
            spanish.format("menu.edit.clear_net", &[("name", "GND")]),
            "Quitar el ruteo de GND",
            "the name placeholder still fills"
        );
        assert_eq!(spanish.plural("cmp.count", 1), "1 componente");
        assert_eq!(spanish.plural("cmp.count", 7), "7 componentes");
        assert_eq!(match_locale("es_ES.UTF-8"), "es");
        for (key, value) in parse(SPANISH_ES).0 {
            let base = english.get(&key);
            assert_eq!(
                placeholders(&base),
                placeholders(&value),
                "es.txt keeps the placeholders of {key}"
            );
        }
    }

    const SPANISH_DRAG_SHORTCUT_KEYS: [&str; 3] = [
        "shortcut.keys.drag_on_empty_canvas",
        "shortcut.keys.middle_drag",
        "shortcut.keys.space_drag",
    ];

    #[test]
    fn spanish_drag_shortcut_labels_name_the_gesture_with_arrastre() {
        let catalog = parse(SPANISH_ES).0;
        for key in SPANISH_DRAG_SHORTCUT_KEYS {
            let value = catalog
                .iter()
                .find(|(k, _)| k.as_str() == key)
                .map(|(_, v)| v.as_str());
            assert!(
                value.is_some_and(|value| value.starts_with("Arrastre")),
                "es.txt key {key} should be defined and start with the noun Arrastre, got {:?}",
                value
            );
        }
    }

    #[test]
    fn spanish_space_drag_label_says_to_hold_space_while_dragging() {
        let value = Catalog::english()
            .with_language("es", SPANISH_ES)
            .get("shortcut.keys.space_drag");
        assert!(
            value.contains("manteniendo") && value.contains("Espacio"),
            "the Spanish space-drag label should say Space is held, got {value:?}"
        );
    }

    #[test]
    fn shortcut_keys_space_drag_spanish_string_still_matches_catalog_or_golden() {
        let from_file = parse(SPANISH_ES)
            .0
            .into_iter()
            .find(|(key, _)| key == "shortcut.keys.space_drag")
            .map(|(_, value)| value);
        let from_catalog = Catalog::english()
            .with_language("es", SPANISH_ES)
            .get("shortcut.keys.space_drag");
        assert_eq!(
            from_catalog,
            from_file.as_deref().unwrap_or_default(),
            "loaded catalog and es.txt should agree on shortcut.keys.space_drag"
        );
        assert_eq!(
            from_catalog, "Arrastre manteniendo Espacio",
            "shortcut.keys.space_drag should keep the expected Spanish wording"
        );
    }

    #[test]
    fn spanish_catalog_uses_informal_address() {
        const BANNED: [&str; 59] = [
            "usted",
            "Usted",
            "librer",
            "palabre",
            "puede pulsar",
            "use una ",
            "use el ",
            "use la ",
            "Desactívelo",
            "Elija",
            "Seleccione",
            "Haga clic",
            "Añada",
            "Empiece",
            "Pruébelo",
            "póngale",
            "cámbiese",
            "Pulse",
            "Escriba",
            "Siga",
            "Cambie",
            "Arrastre",
            "Quite",
            "Déjelo",
            "Marque",
            "Mueva",
            "Desmarque",
            "Guarde",
            "Vuelva",
            "Busque",
            "Copie",
            "Descargue",
            "Elimine",
            "Conecte",
            "Deslice",
            "Acote",
            "Configure",
            "Termine",
            "Revise",
            "Edite",
            "Pruebe",
            "Use el",
            "Use la",
            "Use Corregir",
            "Use Editar",
            "Use Cargar",
            "Ejecute",
            "Borre",
            "Lea",
            "Introduzca",
            "Inicie",
            "Suba",
            "Asigne",
            "Apague",
            "enderécelo",
            "suéltelo",
            "añádalo",
            "Reanude",
            "Reinicie",
        ];
        // Words that are formal wherever they appear, matched whole so that
        // "apliques" still passes.
        const WORD_BANNED: [&str; 3] = ["silencie", "aplique", "ábralo"];
        const PHRASE_BANNED: [&str; 23] = [
            "el arrastra",
            " o arrastra ahora",
            " o cree ",
            " o ajuste el ",
            " que escribió",
            " que comprobó",
            " lo dejó",
            " no la ve,",
            " que abrió:",
            " que puede colocar",
            " que necesita van",
            " que inicie la",
            "use exportar",
            "nombre primero",
            "puede arrastrar",
            "pueda nombrar",
            "esté listo",
            "dónde está en este",
            "lo pida.",
            "donde añade una",
            "en cuanto pulsa ",
            "su propia clave",
            "con su clave",
        ];
        for (key, value) in parse(SPANISH_ES).0 {
            let lower = value.to_lowercase();
            for word in lower.split(|c: char| !c.is_alphabetic()) {
                assert!(
                    !WORD_BANNED.contains(&word),
                    "es.txt key {key} still uses formal Spanish ({word})"
                );
            }
            for token in BANNED {
                // Drag shortcut labels name the gesture with the noun "arrastre".
                if token == "Arrastre" && SPANISH_DRAG_SHORTCUT_KEYS.contains(&key.as_str()) {
                    continue;
                }
                let hit = if token == "librer" || token == "palabre" {
                    lower.contains(token)
                } else if token.chars().next().is_some_and(|c| c.is_uppercase()) {
                    value.contains(token)
                } else {
                    lower.contains(token)
                };
                assert!(!hit, "es.txt key {key} still uses formal Spanish ({token})");
            }
            for phrase in PHRASE_BANNED {
                let hit = if phrase == " no la ve," {
                    value.contains(phrase)
                } else {
                    lower.contains(phrase)
                };
                assert!(
                    !hit,
                    "es.txt key {key} still uses formal Spanish ({phrase})"
                );
            }
        }
    }

    #[test]
    fn the_compare_report_empty_hint_embeds_the_run_compare_label() {
        let run = lookup("menu.file.compare.run", &[]);
        let hint = lookup("menu.file.compare.report_empty", &[("action", &run)]);
        assert!(
            hint.contains(&run),
            "the empty compare report hint should name the Run compare control: {hint}"
        );
        for (tag, catalog) in [("de", GERMAN_DE), ("es", SPANISH_ES), ("fr", FRENCH_FR)] {
            let localized = Catalog::english().with_language(tag, catalog);
            let run_label = localized.get("menu.file.compare.run");
            let hint_label =
                localized.format("menu.file.compare.report_empty", &[("action", &run_label)]);
            assert!(
                hint_label.contains(&run_label),
                "{tag} empty compare report hint should name the run control: {hint_label}"
            );
        }
    }

    #[test]
    fn german_distributor_strings_use_informal_address() {
        let german = Catalog::english().with_language("de", GERMAN_DE);
        let tip = german.get("libws.sources.row.distributor.tip");
        assert!(
            tip.contains("deinem"),
            "de.txt libws.sources.row.distributor.tip should use informal deinem: {tip}"
        );
        assert!(
            !tip.contains("Ihrem"),
            "de.txt libws.sources.row.distributor.tip should not use formal Ihrem: {tip}"
        );
        let caption = german.get("libws.sources.distributors.caption");
        assert!(
            caption.starts_with("Dein"),
            "de.txt libws.sources.distributors.caption should use informal Dein: {caption}"
        );
        assert!(
            !caption.contains("Ihr eigener"),
            "de.txt libws.sources.distributors.caption should not use formal Ihr: {caption}"
        );
    }

    #[test]
    fn distributor_key_strings_use_informal_du() {
        let german = Catalog::english().with_language("de", GERMAN_DE);
        let steps = german.get("library.dock.source.steps");
        assert!(
            steps.contains("erhältst du"),
            "de.txt library.dock.source.steps should use du: {steps}"
        );
        assert!(
            !steps.contains("erhalten Sie"),
            "de.txt library.dock.source.steps should not use Sie: {steps}"
        );
        let portal = german.get("library.dock.source.portal.tip");
        assert!(
            portal.contains("du deinen"),
            "de.txt library.dock.source.portal.tip should use du/deinen: {portal}"
        );
        let need_all = german.get("library.dock.source.need_all");
        assert!(
            need_all.starts_with("Fülle"),
            "de.txt library.dock.source.need_all should use informal Fülle: {need_all}"
        );
        let cors = german.get("library.dock.source.server_cors");
        assert!(
            cors.starts_with("Dein Server"),
            "de.txt library.dock.source.server_cors should use Dein Server: {cors}"
        );
        assert!(
            cors.contains("Verwende"),
            "de.txt library.dock.source.server_cors should use Verwende: {cors}"
        );
    }

    #[test]
    fn de_txt_has_no_formal_reader_address() {
        const BANNED: [&str; 50] = [
            "Wählen Sie",
            "Öffnen Sie",
            "Geben Sie",
            "Drücken Sie",
            "Füllen Sie",
            "Verwenden Sie",
            "Speichern Sie",
            "Klicken Sie",
            "Legen Sie",
            "Prüfen Sie",
            "Beenden Sie",
            "Benennen Sie",
            "Entscheiden Sie",
            "Gehen Sie",
            "erhalten Sie",
            "weisen Sie",
            "laden Sie",
            "finden Sie",
            "können Sie",
            "bis Sie ",
            "wenn Sie ",
            "damit Sie ",
            "nachdem Sie ",
            "dass Sie ",
            "bevor Sie ",
            "Sie aufgehört",
            "kann Sie mit",
            "Sie eine wählen",
            "Sie behalten die Kontrolle",
            "finden Sie immer",
            "Sie bereit sind",
            "Sie Ihren",
            "Sie ihm in",
            "Sie in die Platine",
            "Sie den aus",
            "Sie gerade erstellen",
            "Sie können auch",
            "Sie sehen sie",
            "Ihre Position",
            "Ihren Fortschritt",
            "Ihre Messung",
            "Ihr Kupfer",
            "Ihr Server",
            "Ihre Platine",
            "Ihrem Profilordner",
            "Ihrem Cloud-Konto",
            "Ihren anderen Einstellungen",
            "Ihre eigenen Einstellungen",
            "Ihre letzte Sitzung",
            "Ihrem Computer",
        ];
        for (key, value) in parse(GERMAN_DE).0 {
            for token in BANNED {
                assert!(
                    !value.contains(token),
                    "de.txt key {key} still uses formal reader address ({token})"
                );
            }
        }
    }

    #[test]
    fn third_person_sie_and_ihr_still_correct() {
        let german = Catalog::english().with_language("de", GERMAN_DE);
        assert!(
            german
                .get("library.library_editor.delete_graphic.tip")
                .contains("Sie ändert nur"),
            "de.txt delete_graphic.tip should keep third-person Sie for the graphic"
        );
        assert!(
            german
                .get("schematic.pages.remove.tip")
                .contains("Ihre Bauteile wandern"),
            "de.txt schematic.pages.remove.tip should keep Ihre for the page parts"
        );
        assert!(
            german
                .get("settings.project.classes.remove.tip")
                .contains("Ihre Netze folgen"),
            "de.txt classes.remove.tip should keep Ihre for class nets"
        );
        assert!(
            german
                .get("layer.sub.help")
                .contains("Ihr physikalischer Eintrag"),
            "de.txt layer.sub.help should keep Ihr for the sub-layer entry"
        );
        assert!(
            german
                .get("analyze.entry.placement.tip")
                .contains("Sie haben noch keine eigene Seite"),
            "de.txt analyze.entry.placement.tip should keep Sie for placement checks"
        );
        assert!(
            german
                .get("assistant.undo.body")
                .contains("Sie sind ein Rückgängig-Schritt"),
            "de.txt assistant.undo.body should keep Sie for the assistant changes"
        );
        assert!(
            german
                .get("agents.access.allow.hint")
                .contains("Sie bearbeiten den offenen Entwurf"),
            "de.txt agents.access.allow.hint should keep Sie for the agents"
        );
    }

    #[test]
    fn verb_forms_match_informal_du() {
        let german = Catalog::english().with_language("de", GERMAN_DE);
        assert_eq!(
            german.get("library.dock.source.steps"),
            "So erhältst du einen Schlüssel"
        );
        assert_eq!(
            german.get("library.dock.source.need_all"),
            "Fülle zuerst alle Felder dieser Karte aus."
        );
        let portal = german.get("library.dock.source.portal.tip");
        assert!(
            portal.contains("erstellst"),
            "portal.tip should use du verb erstellst: {portal}"
        );
    }

    #[test]
    fn placeholders_name_and_query_unchanged() {
        let english = Catalog::english();
        let german = Catalog::english().with_language("de", GERMAN_DE);
        for key in [
            "library.dock.source.nothing_stored",
            "library.dock.source.steps",
            "library.dock.source.portal.tip",
            "library.dock.source.server_cors",
        ] {
            let base = english.get(key);
            let translated = german.get(key);
            assert_eq!(
                placeholders(&base),
                placeholders(&translated),
                "de.txt keeps placeholders for {key}"
            );
        }
    }

    #[test]
    fn loading_german_swaps_menu_labels_and_keeps_placeholders() {
        let english = Catalog::english();
        let german = Catalog::english().with_language("de", GERMAN_DE);
        assert_eq!(english.get("menu.file"), "File");
        assert_eq!(german.get("menu.file"), "Datei");
        assert_eq!(german.get("menu.help"), "Hilfe");
        assert_eq!(
            german.format("menu.edit.clear_net", &[("name", "GND")]),
            "Verdrahtung auf GND löschen",
            "the name placeholder still fills"
        );
        assert_eq!(german.plural("cmp.count", 1), "1 Bauteil");
        assert_eq!(german.plural("cmp.count", 7), "7 Bauteile");
        assert_eq!(match_locale("de_DE.UTF-8"), "de");
        for (key, value) in parse(GERMAN_DE).0 {
            let base = english.get(&key);
            assert_eq!(
                placeholders(&base),
                placeholders(&value),
                "de.txt keeps the placeholders of {key}"
            );
        }
    }

    #[test]
    fn decoupling_limit_strings_use_native_accents_in_de_es_and_fr() {
        let german = Catalog::english().with_language("de", GERMAN_DE);
        let tip_de = german.get("rules.fab.decoupling_limit.tip");
        assert!(
            tip_de.contains("Längster"),
            "de.txt decoupling_limit.tip should use an umlaut: {tip_de}"
        );
        assert!(
            !tip_de.contains("Laengster"),
            "de.txt decoupling_limit.tip should not spell Laengster: {tip_de}"
        );

        let spanish = Catalog::english().with_language("es", SPANISH_ES);
        assert_eq!(
            spanish.get("rules.fab.decoupling_limit"),
            "Límite de distancia de desacople"
        );
        let tip_es = spanish.get("rules.fab.decoupling_limit.tip");
        assert!(
            tip_es.contains("más largo") && tip_es.contains("alimentación"),
            "es.txt decoupling_limit.tip should use accents: {tip_es}"
        );
        let clear_tip_es = spanish.get("rules.fab.decoupling_limit.clear.tip");
        assert!(
            clear_tip_es.contains("límite"),
            "es.txt decoupling_limit.clear.tip should use an accent: {clear_tip_es}"
        );

        let french = Catalog::english().with_language("fr", FRENCH_FR);
        assert_eq!(
            french.get("rules.fab.decoupling_limit"),
            "Limite de distance de découplage"
        );
        let tip_fr = french.get("rules.fab.decoupling_limit.tip");
        assert!(
            tip_fr.contains("intégré"),
            "fr.txt decoupling_limit.tip should use an accent: {tip_fr}"
        );
        assert_eq!(
            french.get("rules.fab.decoupling_limit.clear"),
            "Valeur par défaut"
        );
        let clear_tip_fr = french.get("rules.fab.decoupling_limit.clear.tip");
        assert!(
            clear_tip_fr.contains("découplage"),
            "fr.txt decoupling_limit.clear.tip should use an accent: {clear_tip_fr}"
        );
    }

    #[test]
    fn all_four_locale_files_define_decoupling_limit_range() {
        const KEY: &str = "rules.fab.decoupling_limit.range";
        for (name, blob) in [
            ("de.txt", GERMAN_DE),
            ("es.txt", SPANISH_ES),
            ("fr.txt", FRENCH_FR),
            ("pt-BR.txt", PORTUGUESE_PT_BR),
        ] {
            let defined = parse(blob).0.iter().any(|(k, _)| k == KEY);
            assert!(defined, "{name} should define {KEY}");
        }
    }

    #[test]
    fn each_translation_keeps_low_and_high_placeholders() {
        const KEY: &str = "rules.fab.decoupling_limit.range";
        for (name, blob) in [
            ("de.txt", GERMAN_DE),
            ("es.txt", SPANISH_ES),
            ("fr.txt", FRENCH_FR),
            ("pt-BR.txt", PORTUGUESE_PT_BR),
        ] {
            let value = parse(blob)
                .0
                .into_iter()
                .find(|(k, _)| k == KEY)
                .map(|(_, v)| v);
            assert!(
                value
                    .as_ref()
                    .is_some_and(|v| v.contains("{low}") && v.contains("{high}")),
                "{name} should define {KEY} with {{low}} and {{high}}: {:?}",
                value
            );
        }
    }

    #[test]
    fn all_four_catalogs_define_switch_the_route_layer_between() {
        const KEY: &str = "shortcut.switch_the_route_layer_between";
        for (name, blob) in [
            ("de.txt", GERMAN_DE),
            ("es.txt", SPANISH_ES),
            ("fr.txt", FRENCH_FR),
            ("pt-BR.txt", PORTUGUESE_PT_BR),
        ] {
            let defined = parse(blob).0.iter().any(|(k, _)| k == KEY);
            assert!(defined, "{name} should define {KEY}");
        }
    }

    #[test]
    fn all_four_catalogs_define_shift_arrows_and_move_ten_grid_steps_shortcuts() {
        for key in [
            "shortcut.keys.shift_arrows",
            "shortcut.move_the_keyboard_cursor_ten",
        ] {
            for (name, blob) in [
                ("de.txt", GERMAN_DE),
                ("es.txt", SPANISH_ES),
                ("fr.txt", FRENCH_FR),
                ("pt-BR.txt", PORTUGUESE_PT_BR),
            ] {
                let defined = parse(blob).0.iter().any(|(k, _)| k == key);
                assert!(defined, "{name} should define {key}");
            }
        }
    }

    #[test]
    fn footer_tip_in_four_locales_mentions_shift_arrows_and_ten_grid_steps() {
        for (locale, blob) in [
            ("de", GERMAN_DE),
            ("es", SPANISH_ES),
            ("fr", FRENCH_FR),
            ("pt-BR", PORTUGUESE_PT_BR),
        ] {
            let catalog = Catalog::english().with_language(locale, blob);
            let shift = catalog.get("shortcut.keys.shift_arrows");
            let tip = catalog.get("board.footer.key_cursor_xy_mm.tip");
            assert!(
                tip.contains(&shift),
                "{locale} footer tip should name shift+arrows like {shift}: {tip}"
            );
            let lower = tip.to_lowercase();
            let mentions_ten = ["zehn", "diez", "dix", "dez"]
                .iter()
                .any(|word| lower.contains(word));
            assert!(
                mentions_ten,
                "{locale} footer tip should mention ten grid steps: {tip}"
            );
        }
    }

    #[test]
    fn japanese_keyboard_cursor_footer_tip_names_shift_arrows() {
        let tip = Catalog::english()
            .with_language("ja", JAPANESE_JA)
            .get("board.footer.key_cursor_xy_mm.tip");
        assert!(
            tip.contains("Shift") && tip.contains("矢印"),
            "ja.txt board.footer.key_cursor_xy_mm.tip should name Shift+arrows: {tip}"
        );
    }

    #[test]
    fn japanese_keyboard_cursor_footer_tip_says_ten_grid_steps_per_press() {
        let tip = Catalog::english()
            .with_language("ja", JAPANESE_JA)
            .get("board.footer.key_cursor_xy_mm.tip");
        assert!(
            tip.contains("10") && tip.contains("グリッド"),
            "ja.txt board.footer.key_cursor_xy_mm.tip should say each press moves ten grid steps: {tip}"
        );
    }

    #[test]
    fn de_es_and_fr_start_layer_tip_matches_english_micro_meaning() {
        const KEY: &str = "board.via_span.start_layer.tip";
        let english = lookup(KEY, &[]);
        assert!(
            english.contains("no deeper than its hole is wide"),
            "en.json {KEY} should name the micro depth rule: {english}"
        );
        for (tag, blob, needle) in [
            ("de", GERMAN_DE, "nicht tiefer als sein Loch breit"),
            ("es", SPANISH_ES, "no más honda que ancha"),
            ("fr", FRENCH_FR, "pas plus profond que large"),
        ] {
            let tip = Catalog::english().with_language(tag, blob).get(KEY);
            assert!(
                tip.contains(needle),
                "{tag}.txt {KEY} should match the English micro depth rule: {tip}"
            );
        }
    }

    #[test]
    fn no_translated_start_layer_tip_equates_micro_with_blind_only() {
        const KEY: &str = "board.via_span.start_layer.tip";
        for (tag, blob, forbidden) in [
            ("de", GERMAN_DE, "Mikro ist ein"),
            ("de", GERMAN_DE, "Blind-Via"),
            ("es", SPANISH_ES, "micro es una ciega"),
            ("fr", FRENCH_FR, "micro est un borgne"),
        ] {
            let tip = Catalog::english().with_language(tag, blob).get(KEY);
            assert!(
                !tip.contains(forbidden),
                "{tag}.txt {KEY} should not equate micro with blind only: {tip}"
            );
        }
    }

    #[test]
    fn no_translated_start_layer_tip_mentions_laser_drilling_for_micro() {
        const KEY: &str = "board.via_span.start_layer.tip";
        for (tag, blob) in [("de", GERMAN_DE), ("es", SPANISH_ES), ("fr", FRENCH_FR)] {
            let lower = Catalog::english()
                .with_language(tag, blob)
                .get(KEY)
                .to_lowercase();
            assert!(
                !lower.contains("laser") && !lower.contains("láser"),
                "{tag}.txt {KEY} should not say micro vias are laser drilled: {lower}"
            );
        }
    }

    #[test]
    fn french_place_by_rule_none_uses_negation_ne() {
        let french = Catalog::english().with_language("fr", FRENCH_FR);
        let none = french.get("board.inspector.place_by_rule.none");
        assert!(
            none.contains("aucun candidat ne reste sur la carte"),
            "fr.txt place_by_rule.none should use ne: {none}"
        );
    }

    #[test]
    fn loading_french_swaps_menu_labels_and_keeps_placeholders() {
        let english = Catalog::english();
        let french = Catalog::english().with_language("fr", FRENCH_FR);
        assert_eq!(english.get("menu.file"), "File");
        assert_eq!(french.get("menu.file"), "Fichier");
        assert_eq!(french.get("menu.help"), "Aide");
        assert_eq!(
            french.format("menu.edit.clear_net", &[("name", "GND")]),
            "Effacer le câblage sur GND",
            "the name placeholder still fills"
        );
        assert_eq!(french.plural("cmp.count", 1), "1 composant");
        assert_eq!(french.plural("cmp.count", 7), "7 composants");
        assert_eq!(match_locale("fr_FR.UTF-8"), "fr");
        for (key, value) in parse(FRENCH_FR).0 {
            let base = english.get(&key);
            assert_eq!(
                placeholders(&base),
                placeholders(&value),
                "fr.txt keeps the placeholders of {key}"
            );
        }
    }

    #[test]
    fn loading_japanese_swaps_menu_labels_and_keeps_placeholders() {
        let english = Catalog::english();
        let japanese = Catalog::english().with_language("ja", JAPANESE_JA);
        assert_eq!(english.get("menu.file"), "File");
        assert_ne!(japanese.get("menu.file"), english.get("menu.file"));
        assert_eq!(japanese.get("language.name"), "日本語");
        assert_eq!(match_locale("ja_JP.UTF-8"), "ja");
        for (key, value) in parse(JAPANESE_JA).0 {
            let base = english.get(&key);
            assert_eq!(
                placeholders(&base),
                placeholders(&value),
                "ja.txt keeps the placeholders of {key}"
            );
        }
        assert_eq!(plural_category("ja", 1), Category::Other);
        assert_eq!(japanese.plural("cmp.count", 1), "1 部品");
        assert_eq!(japanese.plural("cmp.count", 7), "7 部品");
    }

    #[test]
    fn dotted_suffix_keys_stay_required_without_an_english_other_form() {
        let english = parse_json(ENGLISH).0;
        assert!(!locale_may_omit_plural_key(
            "ja",
            "assistant.run.one",
            &english
        ));
        assert!(locale_may_omit_plural_key("ja", "cmp.count.one", &english));
    }

    #[test]
    fn japanese_plural_keys_use_only_other() {
        let entries = parse(JAPANESE_JA).0;
        assert!(plural_problems("ja", &entries).is_empty());
        assert!(entries.iter().any(|(k, _)| k == "cmp.count.other"));
        assert!(!entries.iter().any(|(k, _)| k == "cmp.count.one"));
    }

    #[test]
    fn loading_brazilian_portuguese_swaps_menu_labels_and_keeps_placeholders() {
        let english = Catalog::english();
        let portuguese = Catalog::english().with_language("pt-BR", PORTUGUESE_PT_BR);
        assert_eq!(english.get("menu.file"), "File");
        assert_eq!(portuguese.get("menu.file"), "Arquivo");
        assert_eq!(portuguese.get("menu.help"), "Ajuda");
        assert_eq!(
            portuguese.format("menu.edit.clear_net", &[("name", "GND")]),
            "Apagar roteamento de GND",
            "the name placeholder still fills"
        );
        assert_eq!(portuguese.plural("cmp.count", 0), "0 peça");
        assert_eq!(portuguese.plural("cmp.count", 1), "1 peça");
        assert_eq!(portuguese.plural("cmp.count", 7), "7 peças");
        assert_eq!(match_locale("pt_BR.UTF-8"), "pt-BR");
        assert_eq!(match_locale("pt.UTF-8"), "pt-BR");
        for (key, value) in parse(PORTUGUESE_PT_BR).0 {
            let base = english.get(&key);
            assert_eq!(
                placeholders(&base),
                placeholders(&value),
                "pt-BR.txt keeps the placeholders of {key}"
            );
        }
    }

    #[test]
    fn the_brazilian_portuguese_catalog_holds_no_spanish_or_literal_mistranslations() {
        // Whole words: Spanish that a converted catalog leaves behind, then Portuguese words
        // for the everyday sense of footprint, pin, pad and drilled hole.
        let wrong = [
            "el",
            "los",
            "las",
            "hay",
            "pero",
            "puede",
            "aún",
            "según",
            "también",
            "pegada",
            "pegadas",
            "alfinete",
            "alfinetes",
            "almofada",
            "almofadas",
            "buraco",
            "buracos",
            "solucionador",
            "solucionadores",
        ];
        for (key, value) in parse(PORTUGUESE_PT_BR).0 {
            // A letter pair after a hyphen is a Portuguese pronoun, as in `conectá-los`.
            for word in value.split(|c: char| !c.is_alphanumeric() && c != '-') {
                assert!(
                    !wrong.contains(&word.to_lowercase().as_str()),
                    "pt-BR.txt key {key} uses `{word}`"
                );
            }
        }
    }

    #[test]
    fn unnatural_wording_and_bad_terms_are_fixed_in_pt_br_txt() {
        let portuguese = Catalog::english().with_language("pt-BR", PORTUGUESE_PT_BR);
        assert_eq!(
            portuguese.get("mixed_line.net_sentence"),
            "A rede {name} se conecta aqui"
        );
        let board = portuguese.get("empty.board");
        assert!(
            board.contains("peças na placa"),
            "empty.board should describe parts on the board: {board}"
        );
        assert!(
            !board.contains("encapsulamentos na placa"),
            "empty.board should not say encapsulamentos on the board: {board}"
        );
        for key in ["analyze.pdn.curve.message", "analyze.pdn.step.message"] {
            let value = portuguese.get(key);
            assert!(
                value.contains("solver"),
                "pt-BR.txt key {key} should keep the solver loanword: {value}"
            );
        }
        assert_eq!(
            portuguese.get("settings.settings_tab.drill_map"),
            "Mapa de furação"
        );
    }

    #[test]
    fn brazilian_portuguese_decoupling_limit_strings_use_domain_terms() {
        let portuguese = Catalog::english().with_language("pt-BR", PORTUGUESE_PT_BR);
        assert_eq!(
            portuguese.get("rules.fab.decoupling_limit"),
            "Limite de distância de desacoplamento"
        );
        let tip = portuguese.get("rules.fab.decoupling_limit.tip");
        assert!(
            tip.contains("alimentação") && tip.contains("capacitor"),
            "pt-BR.txt decoupling_limit.tip should name power pin and capacitor: {tip}"
        );
        let clear_tip = portuguese.get("rules.fab.decoupling_limit.clear.tip");
        assert!(
            clear_tip.contains("desacoplamento"),
            "pt-BR.txt decoupling_limit.clear.tip should name decoupling: {clear_tip}"
        );
    }

    #[test]
    fn every_shipped_language_shows_english_for_a_key_it_lacks() {
        let english = Catalog::english();
        for language in shipped_languages() {
            assert!(!language.name.is_empty(), "{} has no name", language.tag);
            let empty = Catalog::english().with_language(&language.tag, "");
            let shipped = Catalog::for_language(&language.tag);
            for key in english.keys() {
                assert_eq!(empty.get(key), english.get(key), "{}: {key}", language.tag);
                if !shipped.overrides.contains_key(key) {
                    assert_eq!(
                        shipped.get(key),
                        english.get(key),
                        "{}: {key}",
                        language.tag
                    );
                }
            }
        }
    }

    #[test]
    fn missing_key_falls_back_to_english_and_is_reported_once() {
        let french = Catalog::english().with_language("fr", FIXTURE);
        assert_eq!(french.get("menu.file.new"), "New");
        assert_eq!(french.get("menu.file.new"), "New");
        assert_eq!(french.get("no.such.key"), "no.such.key");
        assert_eq!(
            french.missing_keys(),
            vec!["menu.file.new".to_string(), "no.such.key".to_string()]
        );
        assert!(Catalog::english().missing_keys().is_empty());
    }

    #[test]
    fn plural_picks_the_right_template_for_count() {
        let english = Catalog::english();
        assert_eq!(english.plural("cmp.count", 1), "1 part");
        assert_eq!(english.plural("cmp.count", 0), "0 parts");
        assert_eq!(english.plural("cmp.count", 7), "7 parts");
        let french = Catalog::english().with_language("fr", FIXTURE);
        assert_eq!(french.plural("cmp.count", 2), "2 pièces");
    }

    #[test]
    fn french_uses_the_one_form_for_zero_and_one() {
        let french = Catalog::english().with_language("fr", FIXTURE);
        let forms: Vec<String> = [0, 1, 2, 5, 11, 21, 101]
            .iter()
            .map(|n| french.plural("cmp.count", *n))
            .collect();
        assert_eq!(
            forms,
            [
                "0 pièce",
                "1 pièce",
                "2 pièces",
                "5 pièces",
                "11 pièces",
                "21 pièces",
                "101 pièces"
            ]
        );
    }

    #[test]
    fn english_is_left_to_right() {
        assert_eq!(Catalog::english().direction(), Direction::Ltr);
        assert_eq!(Catalog::english().get("language.direction"), "ltr");
        let french = Catalog::english().with_language("fr", FIXTURE);
        assert_eq!(french.direction(), Direction::Ltr);
    }

    #[test]
    fn the_pseudo_rtl_fixture_reports_right_to_left() {
        let rtl = Catalog::english().with_language("qps-rtl", FIXTURE_RTL);
        assert_eq!(rtl.direction(), Direction::Rtl);
        assert_ne!(rtl.get("menu.file"), Catalog::english().get("menu.file"));
        #[cfg(feature = "fixture")]
        {
            assert!(
                shipped_languages()
                    .iter()
                    .any(|l| l.tag == FIXTURE_RTL_TAG && l.name == "Pseudo RTL")
            );
            assert_eq!(
                Catalog::for_language(FIXTURE_RTL_TAG).direction(),
                Direction::Rtl
            );
        }
        // Shipped tags with no key still run right to left.
        for tag in ["ar", "he", "fa", "ur", "ar-EG"] {
            assert_eq!(
                Catalog::english().with_language(tag, "").direction(),
                Direction::Rtl,
                "{tag}"
            );
        }
        assert_eq!(
            Catalog::english().with_language("de", "").direction(),
            Direction::Ltr
        );
    }

    #[test]
    fn portuguese_uses_the_one_form_for_zero_and_one() {
        let text = "cmp.count.one = {count} peça\ncmp.count.other = {count} peças\n";
        for tag in ["pt", "pt-BR"] {
            let pt = Catalog::english().with_language(tag, text);
            assert_eq!(pt.plural("cmp.count", 0), "0 peça");
            assert_eq!(pt.plural("cmp.count", 1), "1 peça");
            assert_eq!(pt.plural("cmp.count", 2), "2 peças");
            assert_eq!(pt.plural("cmp.count", 5), "5 peças");
        }
    }

    #[test]
    fn an_invalid_direction_value_falls_back_to_left_to_right_and_is_reported() {
        let bad = Catalog::english().with_language("xx", "language.direction = sideways\n");
        assert_eq!(bad.direction(), Direction::Ltr);
        assert_eq!(bad.direction(), Direction::Ltr);
        assert_eq!(bad.missing_keys(), vec!["language.direction".to_string()]);
        let good = Catalog::english().with_language("xx", "language.direction = rtl\n");
        assert_eq!(good.direction(), Direction::Rtl);
        assert!(good.missing_keys().is_empty());
    }

    #[test]
    fn the_english_file_still_passes_the_well_formed_test_with_the_new_key() {
        let (entries, errors) = parse_json(ENGLISH);
        assert!(errors.is_empty(), "{errors:?}");
        let count = entries
            .iter()
            .filter(|(k, _)| k == "language.direction")
            .count();
        assert_eq!(count, 1);
        let (rtl, rtl_errors) = parse(FIXTURE_RTL);
        assert!(rtl_errors.is_empty(), "{rtl_errors:?}");
        for (key, value) in rtl {
            let base = entries.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
            assert_eq!(
                base.map(|v| placeholders(v)),
                Some(placeholders(&value)),
                "placeholders of {key} match English"
            );
        }
    }

    #[test]
    fn english_and_spanish_use_the_one_form_only_for_one() {
        let text = "cmp.count.one = {count} pieza\ncmp.count.other = {count} piezas\n";
        let es = Catalog::english().with_language("es", text);
        let en = Catalog::english();
        assert_eq!(es.plural("cmp.count", 0), "0 piezas");
        assert_eq!(es.plural("cmp.count", 1), "1 pieza");
        assert_eq!(es.plural("cmp.count", 2), "2 piezas");
        assert_eq!(es.plural("cmp.count", 5), "5 piezas");
        assert_eq!(en.plural("cmp.count", 0), "0 parts");
        assert_eq!(en.plural("cmp.count", 1), "1 part");
        assert_eq!(en.plural("cmp.count", 2), "2 parts");
        assert_eq!(en.plural("cmp.count", 5), "5 parts");
    }

    /// Counts 0, 1, 2, 5, 11, 21, 101 in order, as category suffixes.
    fn boundary(tag: &str) -> Vec<&'static str> {
        [0, 1, 2, 5, 11, 21, 101]
            .iter()
            .map(|n| plural_category(tag, *n).suffix())
            .collect()
    }

    #[test]
    fn each_shipped_language_maps_the_boundary_counts_to_the_expected_category() {
        let one_other = ["other", "one", "other", "other", "other", "other", "other"];
        assert_eq!(boundary("en"), one_other);
        assert_eq!(boundary("de"), one_other);
        assert_eq!(boundary("es"), one_other);
        let zero_is_one = ["one", "one", "other", "other", "other", "other", "other"];
        assert_eq!(boundary("fr"), zero_is_one);
        assert_eq!(boundary("pt"), zero_is_one);
        assert_eq!(boundary("pt-BR"), zero_is_one);
        assert_eq!(boundary("ja"), ["other"; 7]);
        assert_eq!(boundary("zh"), ["other"; 7]);
        assert_eq!(
            boundary("ru"),
            ["many", "one", "few", "many", "many", "one", "one"]
        );
        assert_eq!(
            boundary("pl"),
            ["many", "one", "few", "many", "many", "many", "many"]
        );
        assert_eq!(
            boundary("ar"),
            ["zero", "one", "two", "few", "many", "many", "other"]
        );
        assert_eq!(
            boundary("he"),
            ["other", "one", "two", "other", "other", "other", "other"]
        );
    }

    #[test]
    fn a_russian_file_may_define_few_and_many_and_they_are_kept() {
        let text = "cmp.count.one = {count} деталь\ncmp.count.few = {count} детали\n\
                    cmp.count.many = {count} деталей\ncmp.count.other = {count} детали\n";
        let ru = Catalog::english().with_language("ru", text);
        assert_eq!(ru.plural("cmp.count", 1), "1 деталь");
        assert_eq!(ru.plural("cmp.count", 3), "3 детали");
        assert_eq!(ru.plural("cmp.count", 5), "5 деталей");
        assert_eq!(ru.plural("cmp.count", 21), "21 деталь");
        assert!(ru.missing_keys().is_empty());
        assert!(plural_problems("ru", &parse(text).0).is_empty());
    }

    #[test]
    fn a_language_file_must_define_other_for_every_plural_base() {
        let entries = parse("cmp.count.one = {count} peça\n").0;
        assert_eq!(
            plural_problems("pt", &entries),
            vec!["cmp.count: no `.other` form".to_string()]
        );
        assert!(plural_problems("fr", &parse(FIXTURE).0).is_empty());
    }

    #[test]
    fn a_language_file_may_not_define_a_category_its_language_does_not_use() {
        let entries = parse("cmp.count.one = {count}\ncmp.count.other = {count}\n").0;
        assert_eq!(plural_problems("ja", &entries).len(), 1);
        assert!(plural_problems("ja", &entries)[0].contains("cmp.count.one"));
        assert!(plural_problems("en", &entries).is_empty());
    }

    #[test]
    fn a_missing_category_falls_back_to_other() {
        let text = "cmp.count.other = {count} Teile\n";
        let de = Catalog::english().with_language("de", text);
        assert_eq!(de.plural("cmp.count", 1), "1 part");
        let ru = Catalog::english().with_language("ru", text);
        assert_eq!(ru.plural("cmp.count", 5), "5 Teile");
    }

    #[test]
    fn length_fields_convert_between_mm_and_mils() {
        let ten_mil = length_mm_to_project(0.254, "mil");
        assert!((ten_mil - 10.0).abs() < 1e-9);
        assert!((length_project_to_mm(ten_mil, "mil") - 0.254).abs() < 1e-9);
        let suffix = length_unit_suffix("mil");
        assert!(suffix.ends_with("mil"));
    }

    #[test]
    fn format_length_honours_project_unit() {
        let c = Catalog::english();
        assert_eq!(c.format_length(2.54, "mm"), "2.54 mm");
        assert_eq!(c.format_length(2.54, "mil"), "100.0 mil");
        assert_eq!(c.format_length(25.4, "inch"), "1.000 in");
        assert_eq!(c.format_length(1.0, "furlong"), "1.000 mm");
        assert_eq!(c.format_length(0.127, "mm"), "0.127 mm");
    }

    #[test]
    fn a_small_width_keeps_enough_digits_in_inches() {
        let c = Catalog::english();
        assert_eq!(c.format_length(0.127, "inch"), "0.00500 in");
        assert_eq!(c.format_length(0.127, "mil"), "5.00 mil");
    }

    #[test]
    fn nine_point_nine_nine_nine_mil_displays_as_ten_point_zero_mil() {
        let c = Catalog::english();
        assert_eq!(c.format_length(9.9999 * 0.0254, "mil"), "10.0 mil");
    }

    #[test]
    fn sub_threshold_mil_values_keep_two_decimals_after_rounding() {
        let c = Catalog::english();
        assert_eq!(c.format_length(9.994 * 0.0254, "mil"), "9.994 mil");
        assert_eq!(c.format_length(9.999 * 0.0254, "mil"), "9.999 mil");
    }

    #[test]
    fn inch_value_rounding_up_to_zero_point_zero_one_displays_as_zero_point_zero_one() {
        let c = Catalog::english();
        let mm = 0.00999995 * 25.4;
        assert_eq!(c.format_length(mm, "inch"), "0.010 in");
    }

    #[test]
    fn just_below_mil_and_inch_thresholds() {
        let c = Catalog::english();
        assert_eq!(c.format_length(9.999 * 0.0254, "mil"), "9.999 mil");
        let mm = 0.009999 * 25.4;
        assert_eq!(c.format_length(mm, "inch"), "0.009999 in");
    }

    #[test]
    fn inch_and_mil_length_labels_round_trip_within_a_thousandth_of_a_mm() -> Result<(), String> {
        let c = Catalog::english();
        for mm in [0.127_f64, 0.128, 0.2, 2.54] {
            for unit in ["mil", "inch"] {
                let label = c.format_length(mm, unit);
                let number = label
                    .split_whitespace()
                    .next()
                    .ok_or_else(|| format!("no number in {label}"))?;
                let value = numbers::parse_number(number)?;
                let back_mm = match unit {
                    "mil" => value * 0.0254,
                    "inch" => value * 25.4,
                    _ => value,
                };
                assert!(
                    (back_mm - mm).abs() <= 0.001,
                    "{label} should round-trip {mm} mm, got {back_mm}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn the_english_file_is_well_formed() {
        let (entries, errors) = parse_json(ENGLISH);
        assert!(errors.is_empty(), "{errors:?}");
        let mut seen = BTreeSet::new();
        for (key, _) in &entries {
            assert!(seen.insert(key.clone()), "duplicate key {key}");
        }
        for (key, value) in parse(FIXTURE).0 {
            let base = entries.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
            assert_eq!(
                base.map(|v| placeholders(v)),
                Some(placeholders(&value)),
                "placeholders of {key} match English"
            );
        }
    }

    #[test]
    fn the_scanner_finds_literals_and_keys() {
        let source =
            "fn demo(ui: u8) {\n ui.button(\n \"Hi\")\n .on_hover_text(t!(\"app.home\")); }";
        let body = scan::fn_body(source, "demo");
        assert!(body.is_some_and(|b| scan::literal_violations(b).len() == 1));
        assert_eq!(scan::referenced_keys(source), vec!["app.home".to_string()]);
    }

    #[test]
    fn literal_violations_catch_menu_button_caption_and_suffix() -> Result<(), String> {
        let menu = r#"fn demo(ui: &mut egui::Ui) { ui.menu_button("Open files", |_| {}); }"#;
        let Some(body) = scan::fn_body(menu, "demo") else {
            return Err("demo body missing for menu_button sample".into());
        };
        assert!(
            scan::literal_violations(body)
                .iter()
                .any(|v| v.contains("menu_button")),
            "menu_button literal: {:?}",
            scan::literal_violations(body)
        );

        let caption =
            r#"fn demo(ui: &mut egui::Ui) { ui.label(crate::fonts::caption("Status note")); }"#;
        let Some(body) = scan::fn_body(caption, "demo") else {
            return Err("demo body missing for caption sample".into());
        };
        assert!(
            scan::literal_violations(body)
                .iter()
                .any(|v| v.contains("fonts::caption")),
            "fonts::caption literal: {:?}",
            scan::literal_violations(body)
        );

        let suffix =
            r#"fn demo(ui: &mut egui::Ui) { ui.add(egui::DragValue::new(&mut v).suffix(" mm")); }"#;
        let Some(body) = scan::fn_body(suffix, "demo") else {
            return Err("demo body missing for suffix sample".into());
        };
        assert!(
            scan::literal_violations(body)
                .iter()
                .any(|v| v.contains("suffix")),
            "suffix literal: {:?}",
            scan::literal_violations(body)
        );
        Ok(())
    }

    #[test]
    fn a_bad_tag_or_the_system_tag_gives_a_working_catalog() {
        assert_eq!(Catalog::for_language("zz").tag(), "en");
        assert_eq!(match_locale("xx_XX.UTF-8"), "en");
        assert_eq!(Catalog::for_language("").get("menu.file"), "File");
    }

    #[test]
    fn the_system_language_hint_overrides_the_environment() {
        clear_system_language_hint();
        let _hint = system_language_hint_scope("fr-FR");
        assert_eq!(resolve_system_language(), "fr");
        assert_eq!(Catalog::for_language(SYSTEM).get("menu.file"), "Fichier");
    }

    #[test]
    fn the_macro_fills_placeholders_from_the_active_catalog() {
        activate(&Arc::new(Catalog::english()));
        assert_eq!(t!("menu.file"), "File");
        assert_eq!(
            t!("menu.edit.clear_net", name = "GND"),
            "Clear wiring on GND"
        );
    }

    #[test]
    fn english_catalog_loads_from_the_json_file() -> Result<(), String> {
        let (entries, errors) = parse_json(ENGLISH);
        if !errors.is_empty() {
            return Err(format!("en.json failed to parse: {errors:?}"));
        }
        let catalog = Catalog::english();
        assert_eq!(
            catalog.english.len(),
            entries.len(),
            "every entry in the file is in the catalog"
        );
        assert_eq!(catalog.get("language.name"), "English");
        assert_eq!(catalog.get("language.direction"), "ltr");
        assert_eq!(catalog.get("app.name"), "PCBCraft");
        assert_eq!(
            catalog.get("libws.refresh_started"),
            "Asking the suppliers for current prices."
        );
        assert_eq!(
            catalog.get("library.drop.unreadable"),
            "Could not read {file}: {why}"
        );
        Ok(())
    }

    #[test]
    fn layer_change_finding_has_a_catalog_title() -> Result<(), String> {
        let key = "check.layer_change";
        let catalog = Catalog::english();
        assert!(
            catalog.defines(key),
            "the layer_change check needs a catalog title"
        );
        let title = lookup(key, &[]);
        assert_ne!(title, key, "lookup must not return the raw catalog key");
        assert_eq!(title, "Layer change");
        Ok(())
    }

    #[test]
    fn the_catalog_drops_unused_laser_rivets_heading_keys() {
        let catalog = Catalog::english();
        for key in ["laser.rivets", "laser.rivets.tip"] {
            assert!(
                !catalog.defines(key),
                "en.json must not define unused key {key}"
            );
        }
    }

    #[test]
    fn json_catalog_rejects_a_non_string_value() -> Result<(), String> {
        for bad in [
            r#"{"app.name": 42}"#,
            r#"{"app.name": true}"#,
            r#"{"app.name": null}"#,
            r#"{"app.name": ["PCBCraft"]}"#,
            r#"{"app.name": {"nested": "PCBCraft"}}"#,
        ] {
            let err = Catalog::from_english_json(bad)
                .err()
                .ok_or_else(|| format!("expected non-string value to fail: {bad}"))?;
            assert!(
                err.iter().any(|e| e.reason.contains("non-string value")),
                "expected non-string error for {bad}, got {err:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn json_catalog_rejects_a_bad_key() -> Result<(), String> {
        let err = Catalog::from_english_json(r#"{"Bad.Key": "Hello"}"#)
            .err()
            .ok_or_else(|| "expected uppercase key to fail".to_string())?;
        assert!(
            err.iter().any(|e| e.reason.contains("bad key")),
            "expected bad key error, got {err:?}"
        );
        Ok(())
    }

    #[test]
    fn json_catalog_keeps_plural_and_placeholder_entries() -> Result<(), String> {
        let catalog = Catalog::english();
        assert_eq!(
            catalog.get("menu.file.compare.changes.one"),
            "Compare: {count} change from the baseline."
        );
        assert_eq!(
            catalog.get("menu.file.compare.changes.other"),
            "Compare: {count} changes from the baseline."
        );
        assert_eq!(
            catalog.plural("menu.file.compare.changes", 1),
            "Compare: 1 change from the baseline."
        );
        assert_eq!(
            catalog.plural("menu.file.compare.changes", 3),
            "Compare: 3 changes from the baseline."
        );
        Ok(())
    }
}

/// Source scanning shared by `cargo xtask strings check` and the ui-egui
/// guard test.
pub mod scan {
    /// Calls whose first argument is text a person reads (compact match for
    /// converted function bodies).
    const TEXT_CALLS: [&str; 15] = [
        "button(",
        "menu_button(",
        "on_hover_text(",
        "on_disabled_hover_text(",
        "RichText::new(",
        "Label::new(",
        "label(",
        "heading(",
        "hint_text(",
        "selectable_label(",
        "checkbox(",
        "tap_button(",
        "ComboBox::from_label(",
        "fonts::caption(",
        "suffix(",
    ];

    /// Same set as the localization gate in `xtask/src/i18n.rs`, plus method
    /// names that carry readable text.
    const UI_TEXT_CALLS: [&str; 19] = [
        ".button(",
        ".small_button(",
        ".menu_button(",
        ".label(",
        ".heading(",
        ".on_hover_text(",
        ".on_disabled_hover_text(",
        ".strong(",
        ".weak(",
        "RichText::new(",
        "Label::new(",
        "Button::new(",
        ".hint_text(",
        ".selectable_label(",
        ".checkbox(",
        ".tap_button(",
        "ComboBox::from_label(",
        "fonts::caption(",
        ".suffix(",
    ];

    enum OpenString {
        Normal,
        Raw { hashes: usize },
    }

    struct BracketNestScan {
        in_block_comment: bool,
        open_string: Option<OpenString>,
    }

    fn utf8_char_len(bytes: &[u8], at: usize) -> Option<usize> {
        let tail = bytes.get(at..)?;
        let text = std::str::from_utf8(tail).ok()?;
        let ch = text.chars().next()?;
        Some(ch.len_utf8())
    }

    fn skip_char_literal_escape(bytes: &[u8], i: &mut usize) {
        *i += 1;
        if *i >= bytes.len() {
            return;
        }
        match bytes[*i] {
            b'x' => {
                *i += 1;
                for _ in 0..2 {
                    if *i < bytes.len() && bytes[*i].is_ascii_hexdigit() {
                        *i += 1;
                    }
                }
            }
            b'u' => {
                *i += 1;
                if *i < bytes.len() && bytes[*i] == b'{' {
                    *i += 1;
                    while *i < bytes.len() && bytes[*i] != b'}' {
                        if bytes[*i].is_ascii_hexdigit() || bytes[*i] == b'_' {
                            *i += 1;
                        } else {
                            break;
                        }
                    }
                    if *i < bytes.len() && bytes[*i] == b'}' {
                        *i += 1;
                    }
                }
            }
            _ => {
                *i += 1;
            }
        }
    }

    fn skip_char_literal_or_lifetime(bytes: &[u8], i: &mut usize) {
        *i += 1;
        if *i >= bytes.len() {
            return;
        }
        if bytes[*i] == b'\\' {
            skip_char_literal_escape(bytes, i);
            if *i < bytes.len() && bytes[*i] == b'\'' {
                *i += 1;
            }
            return;
        }
        let start = *i;
        if let Some(len) = utf8_char_len(bytes, start) {
            *i += len;
            if *i < bytes.len() && bytes[*i] == b'\'' {
                *i += 1;
                return;
            }
        }
        *i = start;
        while *i < bytes.len() && (bytes[*i].is_ascii_alphanumeric() || bytes[*i] == b'_') {
            *i += 1;
        }
    }

    /// Advance inside a normal or byte string; return true when the closing
    /// quote was consumed.
    fn advance_normal_string(bytes: &[u8], i: &mut usize) -> bool {
        while *i < bytes.len() {
            if bytes[*i] == b'\\' {
                if *i + 1 < bytes.len() && bytes[*i + 1] == b'\n' {
                    *i += 2;
                    continue;
                }
                if *i + 1 < bytes.len() {
                    *i += 2;
                    continue;
                }
                *i += 1;
                continue;
            }
            if bytes[*i] == b'"' {
                *i += 1;
                return true;
            }
            *i += 1;
        }
        false
    }

    /// Advance inside a raw string body; return true when the closing `"#…`
    /// delimiter was consumed.
    fn advance_raw_string(bytes: &[u8], i: &mut usize, hashes: usize) -> bool {
        while *i < bytes.len() {
            if bytes[*i] == b'"' {
                let mut j = *i + 1;
                let mut seen = 0usize;
                while j < bytes.len() && bytes[j] == b'#' && seen < hashes {
                    seen += 1;
                    j += 1;
                }
                if seen == hashes {
                    *i = j;
                    return true;
                }
            }
            *i += 1;
        }
        false
    }

    fn raw_string_hashes_after_r(bytes: &[u8], i: &mut usize) -> Option<usize> {
        let start = *i;
        let mut hashes = 0usize;
        while *i < bytes.len() && bytes[*i] == b'#' {
            hashes += 1;
            *i += 1;
        }
        if *i >= bytes.len() || bytes[*i] != b'"' {
            *i = start;
            return None;
        }
        *i += 1;
        Some(hashes)
    }

    fn try_skip_literal(bytes: &[u8], i: &mut usize, scan: &mut BracketNestScan) -> bool {
        let at = *i;
        if bytes[at] == b'b' && at + 1 < bytes.len() {
            let mut j = at + 1;
            if bytes[j] == b'"' {
                *i = j + 1;
                if !advance_normal_string(bytes, i) {
                    scan.open_string = Some(OpenString::Normal);
                }
                return true;
            }
            if bytes[j] == b'\'' {
                *i = j;
                skip_char_literal_or_lifetime(bytes, i);
                return true;
            }
            if bytes[j] == b'r' {
                j += 1;
                let mut k = j;
                if let Some(hashes) = raw_string_hashes_after_r(bytes, &mut k) {
                    *i = k;
                    if !advance_raw_string(bytes, i, hashes) {
                        scan.open_string = Some(OpenString::Raw { hashes });
                    }
                    return true;
                }
            }
        }
        if bytes[at] == b'r' {
            let mut j = at + 1;
            if let Some(hashes) = raw_string_hashes_after_r(bytes, &mut j) {
                *i = j;
                if !advance_raw_string(bytes, i, hashes) {
                    scan.open_string = Some(OpenString::Raw { hashes });
                }
                return true;
            }
        }
        if bytes[at] == b'"' {
            *i = at + 1;
            if !advance_normal_string(bytes, i) {
                scan.open_string = Some(OpenString::Normal);
            }
            return true;
        }
        if bytes[at] == b'\'' {
            skip_char_literal_or_lifetime(bytes, i);
            return true;
        }
        false
    }

    /// Update nesting counters on `line`, skipping literals and comments.
    fn update_bracket_nesting(
        line: &str,
        scan: &mut BracketNestScan,
        brace: &mut i32,
        paren: &mut i32,
        bracket: &mut i32,
    ) {
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if let Some(ref mode) = scan.open_string {
                let closed = match mode {
                    OpenString::Normal => advance_normal_string(bytes, &mut i),
                    OpenString::Raw { hashes } => advance_raw_string(bytes, &mut i, *hashes),
                };
                if closed {
                    scan.open_string = None;
                } else {
                    break;
                }
                continue;
            }
            if scan.in_block_comment {
                if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    scan.in_block_comment = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                break;
            }
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2;
                loop {
                    if i >= bytes.len() {
                        scan.in_block_comment = true;
                        break;
                    }
                    if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if try_skip_literal(bytes, &mut i, scan) {
                continue;
            }
            match bytes[i] {
                b'{' => *brace += 1,
                b'}' => *brace -= 1,
                b'(' => *paren += 1,
                b')' => *paren -= 1,
                b'[' => *bracket += 1,
                b']' => *bracket -= 1,
                _ => {}
            }
            i += 1;
        }
    }

    fn nesting_balanced(brace: i32, paren: i32, bracket: i32) -> bool {
        brace <= 0 && paren <= 0 && bracket <= 0
    }

    /// True when a single-line `#[cfg(test)]` tail is a struct field or enum
    /// variant that ends on this line, not a `fn` or `where` predicate.
    fn cfg_test_item_may_end_on_comma(trimmed: &str) -> bool {
        if trimmed.contains(" fn ")
            || trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub(crate) fn ")
            || trimmed.starts_with("pub(super) fn ")
            || trimmed.starts_with("mod ")
            || trimmed.starts_with("pub mod ")
            || trimmed.starts_with("impl ")
            || trimmed.starts_with("struct ")
            || trimmed.starts_with("enum ")
            || trimmed == "where"
            || trimmed.starts_with("where ")
        {
            return false;
        }
        if !trimmed.ends_with(',') {
            return false;
        }
        if let Some((before_colon, _)) = trimmed.split_once(':') {
            let name = before_colon.trim();
            if name.len() == 1 && name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                return false;
            }
            return true;
        }
        true
    }

    fn cfg_test_skip_may_end(
        trimmed: &str,
        brace: i32,
        paren: i32,
        bracket: i32,
        comma_ok: bool,
        nest_scan: &BracketNestScan,
    ) -> bool {
        if nest_scan.open_string.is_some() || nest_scan.in_block_comment {
            return false;
        }
        if !nesting_balanced(brace, paren, bracket) {
            return false;
        }
        if trimmed.ends_with(';') || trimmed.ends_with('}') {
            return true;
        }
        comma_ok && trimmed.ends_with(',')
    }

    /// Drop `#[cfg(test)]` items so scans still see production UI after an
    /// early test-only `mod` declaration.
    pub fn without_cfg_test_items(source: &str) -> String {
        let mut out = String::with_capacity(source.len());
        let mut skip = false;
        let mut brace = 0i32;
        let mut paren = 0i32;
        let mut bracket = 0i32;
        let mut comma_ok = false;
        let mut awaiting_field_kind = false;
        let mut nest_scan = BracketNestScan {
            in_block_comment: false,
            open_string: None,
        };
        for line in source.lines() {
            let trimmed = line.trim();
            if trimmed == "#[cfg(test)]" {
                skip = true;
                brace = 0;
                paren = 0;
                bracket = 0;
                comma_ok = false;
                awaiting_field_kind = true;
                nest_scan = BracketNestScan {
                    in_block_comment: false,
                    open_string: None,
                };
                continue;
            }
            if trimmed.starts_with("#[cfg(test)] ") {
                skip = true;
                brace = 0;
                paren = 0;
                bracket = 0;
                nest_scan.in_block_comment = false;
                nest_scan.open_string = None;
                let rest = trimmed["#[cfg(test)]".len()..].trim_start();
                comma_ok = cfg_test_item_may_end_on_comma(rest);
                awaiting_field_kind = false;
                update_bracket_nesting(rest, &mut nest_scan, &mut brace, &mut paren, &mut bracket);
                if cfg_test_skip_may_end(rest, brace, paren, bracket, comma_ok, &nest_scan) {
                    skip = false;
                    comma_ok = false;
                }
                continue;
            }
            if skip {
                if awaiting_field_kind && !trimmed.is_empty() {
                    comma_ok = cfg_test_item_may_end_on_comma(trimmed);
                    awaiting_field_kind = false;
                }
                if trimmed == "where" || trimmed.starts_with("where ") {
                    comma_ok = false;
                }
                update_bracket_nesting(line, &mut nest_scan, &mut brace, &mut paren, &mut bracket);
                if cfg_test_skip_may_end(trimmed, brace, paren, bracket, comma_ok, &nest_scan) {
                    skip = false;
                    comma_ok = false;
                    awaiting_field_kind = false;
                    nest_scan.in_block_comment = false;
                    nest_scan.open_string = None;
                }
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    /// Next index of `needle` in `code` that is not inside a comment or string.
    fn find_needle_in_code(code: &str, needle: &str, from: usize) -> Option<usize> {
        let needle_bytes = needle.as_bytes();
        let bytes = code.as_bytes();
        let mut i = from;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < bytes.len() {
                    i += 2;
                }
                continue;
            }
            if bytes[i] == b'"' {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
                continue;
            }
            if bytes[i] == b'\'' {
                if bytes.get(i + 1) == Some(&b'\\') {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                } else if bytes.get(i + 2) == Some(&b'\'') {
                    i += 3;
                } else {
                    i += 1;
                    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                }
                continue;
            }
            if i + needle_bytes.len() <= bytes.len()
                && &bytes[i..i + needle_bytes.len()] == needle_bytes
            {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn helper_call_name_starts_at(code: &str, name_start: usize) -> bool {
        if name_start == 0 {
            return true;
        }
        let prev = code.as_bytes()[name_start - 1];
        !(prev.is_ascii_alphanumeric() || prev == b'_')
    }

    /// Count `{name}(` in production `source`, not the helper's own `fn` line.
    ///
    /// Only whole names count: a longer identifier whose suffix equals `name` is ignored.
    /// Matches inside comments and string literals are ignored.
    pub fn plural_message_helper_calls(source: &str, name: &str) -> usize {
        let code = without_cfg_test_items(source);
        let needle = format!("{name}(");
        let mut count = 0usize;
        let mut from = 0usize;
        while let Some(abs) = find_needle_in_code(&code, &needle, from) {
            let line_start = code[..abs].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let line_end = code[abs..]
                .find('\n')
                .map(|i| abs + i)
                .unwrap_or(code.len());
            let line = &code[line_start..line_end];
            let rel = abs - line_start;
            let before_name = line[..rel].trim_end();
            let is_def = before_name.ends_with("fn") || before_name.ends_with("pub fn");
            if !is_def && helper_call_name_starts_at(&code, abs) {
                count += 1;
            }
            from = abs + needle.len();
        }
        count
    }

    fn looks_like_words(text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        chars
            .windows(2)
            .any(|w| w[0].is_alphabetic() && w[1].is_alphabetic())
    }

    /// The inside of the first `(...)` in `text`, which must start with `(`.
    fn balanced_parens_inside(text: &str) -> Option<&str> {
        if !text.starts_with('(') {
            return None;
        }
        let from = 1;
        let mut depth = 1usize;
        for (i, c) in text[from..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&text[from..from + i]);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn first_string_literal(after_call: &str) -> Option<String> {
        let after = after_call.trim_start();
        if !after.starts_with('"') {
            return None;
        }
        let mut text = String::new();
        let mut chars = after[1..].chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(e) = chars.next() {
                    text.push(e);
                }
                continue;
            }
            if c == '"' {
                return Some(text);
            }
            text.push(c);
        }
        None
    }

    /// True when the opening `"` belongs to a `t!("key")` catalog lookup, not `format!` or similar.
    fn opens_catalog_macro_key_literal(before_open_quote: &str) -> bool {
        let trimmed = before_open_quote.trim_end();
        let Some(t_at) = trimmed.rfind("t!(") else {
            return false;
        };
        if t_at + 3 != trimmed.len() {
            return false;
        }
        let preceded_by_ident = trimmed[..t_at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        !preceded_by_ident
    }

    /// Quoted strings inside `format!(...)` args, except `t!("key")` catalog keys.
    fn format_macro_user_visible_literals(inner: &str) -> Vec<String> {
        let mut out = Vec::new();
        let bytes = inner.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' {
                let before = &inner[..i];
                i += 1;
                let mut lit = String::new();
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < bytes.len() {
                            lit.push(bytes[i] as char);
                        }
                    } else {
                        lit.push(bytes[i] as char);
                    }
                    i += 1;
                }
                if !opens_catalog_macro_key_literal(before) && !is_dotted_key_template(&lit) {
                    out.push(strip_format_placeholders(&lit));
                }
            }
            i += 1;
        }
        out
    }

    /// Replace `{...}` format placeholders with spaces, preserving escaped `{{` and `}}`.
    fn strip_format_placeholders(template: &str) -> String {
        let mut out = String::with_capacity(template.len());
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '{' {
                if chars.peek() == Some(&'{') {
                    out.push('{');
                    chars.next();
                    continue;
                }
                for next in chars.by_ref() {
                    if next == '}' {
                        break;
                    }
                }
                out.push(' ');
            } else if c == '}' && chars.peek() == Some(&'}') {
                out.push('}');
                chars.next();
            } else {
                out.push(c);
            }
        }
        out
    }

    /// True when `template` with `{...}` removed is a key or ID template like
    /// `help.group.{id}` or `part-record-{id}` (contains `.`, `:`, `/`, `-`, or `_`
    /// and no whitespace).
    fn is_dotted_key_template(template: &str) -> bool {
        let mut compact = String::new();
        let mut had_placeholder = false;
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '{' {
                if chars.peek() == Some(&'{') {
                    compact.push('{');
                    chars.next();
                    continue;
                }
                had_placeholder = true;
                for next in chars.by_ref() {
                    if next == '}' {
                        break;
                    }
                }
            } else if c == '}' && chars.peek() == Some(&'}') {
                compact.push('}');
            } else {
                compact.push(c);
            }
        }
        let has_sep = compact.contains('.')
            || (had_placeholder && compact.chars().any(|c| matches!(c, ':' | '/' | '-' | '_')));
        has_sep
            && !compact.chars().any(char::is_whitespace)
            && compact
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '/' | '_' | '-'))
    }

    fn user_visible_literals_after_call(after_call: &str) -> Vec<String> {
        let after = after_call.trim_start();
        if after.starts_with('"') {
            return first_string_literal(after).into_iter().collect();
        }
        if let Some(rest) = after.strip_prefix("format!") {
            let rest = rest.trim_start();
            if let Some(inner) = balanced_parens_inside(rest) {
                return format_macro_user_visible_literals(inner);
            }
        }
        Vec::new()
    }

    struct HelperFn {
        file: String,
        stem: String,
        name: String,
        is_method: bool,
        literals: Vec<String>,
    }

    fn skip_non_code_at(bytes: &[u8], i: &mut usize) -> bool {
        if *i + 1 < bytes.len() && bytes[*i] == b'/' && bytes[*i + 1] == b'/' {
            *i += 2;
            while *i < bytes.len() && bytes[*i] != b'\n' {
                *i += 1;
            }
            return true;
        }
        if *i + 1 < bytes.len() && bytes[*i] == b'/' && bytes[*i + 1] == b'*' {
            *i += 2;
            while *i + 1 < bytes.len() && !(bytes[*i] == b'*' && bytes[*i + 1] == b'/') {
                *i += 1;
            }
            *i = (*i + 2).min(bytes.len());
            return true;
        }
        let mut dummy = BracketNestScan {
            in_block_comment: false,
            open_string: None,
        };
        try_skip_literal(bytes, i, &mut dummy)
    }

    /// Match a balanced `(...)` or `{...}` span in `text` starting at `open` while
    /// skipping strings and comments, returning the slice inside the delimiters.
    fn balanced_delimited_code(text: &str, open: u8, close: u8) -> Option<&str> {
        let bytes = text.as_bytes();
        if bytes.first() != Some(&open) {
            return None;
        }
        let mut depth = 1usize;
        let mut i = 1usize;
        while i < bytes.len() {
            if skip_non_code_at(bytes, &mut i) {
                continue;
            }
            if bytes[i] == open {
                depth += 1;
            } else if bytes[i] == close {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[1..i]);
                }
            }
            i += 1;
        }
        None
    }

    fn file_module_stem(file_path: &str) -> String {
        let normalized = file_path.replace('\\', "/");
        if let Some(dir) = normalized.strip_suffix("/mod.rs") {
            return dir.rsplit('/').next().unwrap_or("mod").to_owned();
        }
        let file = normalized.rsplit('/').next().unwrap_or(&normalized);
        file.strip_suffix(".rs").unwrap_or(file).to_owned()
    }

    fn same_dir(a: &str, b: &str) -> bool {
        if a.is_empty() || b.is_empty() {
            return false;
        }
        let dir_a = a.rsplit_once('/').map_or("", |(d, _)| d);
        let dir_b = b.rsplit_once('/').map_or("", |(d, _)| d);
        !dir_a.is_empty() && dir_a == dir_b
    }

    fn is_ident_byte(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_'
    }

    fn is_text_return_type(ret: &str) -> bool {
        let ret = ret.trim();
        matches!(
            ret,
            "String"
                | "&str"
                | "&'static str"
                | "Option<String>"
                | "Option<&str>"
                | "Option<&'static str>"
                | "Cow<'_, str>"
                | "std::borrow::Cow<'_, str>"
        ) || (ret.starts_with('&') && ret.ends_with("str"))
    }

    fn helper_params_are_method(params: &str) -> bool {
        let p = params.trim_start();
        p.starts_with("&self")
            || p.starts_with("&mut self")
            || p == "self"
            || p.starts_with("self:")
            || p.starts_with("self,")
            || p.starts_with("mut self")
    }

    fn skip_ws(bytes: &[u8], i: &mut usize) {
        while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
            *i += 1;
        }
    }

    fn skip_generics(bytes: &[u8], i: &mut usize) {
        if *i >= bytes.len() || bytes[*i] != b'<' {
            return;
        }
        let mut depth = 1usize;
        *i += 1;
        while *i < bytes.len() && depth > 0 {
            if bytes[*i] == b'<' {
                depth += 1;
            } else if bytes[*i] == b'>' {
                depth -= 1;
            }
            *i += 1;
        }
    }

    /// Scan `body` for `format!` templates/args and returned string literals.
    fn helper_body_user_visible_literals(body: &str) -> Vec<String> {
        let mut out = Vec::new();
        let bytes = body.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                continue;
            }
            if bytes[i] == b'\'' {
                skip_char_literal_or_lifetime(bytes, &mut i);
                continue;
            }
            if body[i..].starts_with("format!") && (i == 0 || !is_ident_byte(bytes[i - 1])) {
                let after = &body[i + "format!".len()..];
                let trimmed = after.trim_start();
                if let Some(inner) = balanced_delimited_code(trimmed, b'(', b')') {
                    for lit in format_macro_user_visible_literals(inner) {
                        if looks_like_words(&lit) {
                            out.push(lit);
                        }
                    }
                    let offset = body.len() - after.len() + (after.len() - trimmed.len()) + 1;
                    i = offset;
                    continue;
                }
            }
            if bytes[i] == b'"' {
                let start = i;
                if let Some(lit) = first_string_literal(&body[start..]) {
                    let mut end = start + 1;
                    let _ = advance_normal_string(bytes, &mut end);
                    let before = body[..start].trim_end();
                    let after = body[end..].trim_start();
                    let is_pattern = after.starts_with("=>") || after.starts_with('|');
                    let has_return_kw = before.strip_suffix("return").is_some_and(|head| {
                        head.chars()
                            .next_back()
                            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                    });
                    let in_return_pos = before.ends_with("=>")
                        || has_return_kw
                        || before.ends_with("unwrap_or(")
                        || before.ends_with("unwrap_or_else(||")
                        || after.starts_with(".to_owned()")
                        || after.starts_with(".to_string()")
                        || after.starts_with(".into()")
                        || ((before.ends_with('{') || before.ends_with("else {"))
                            && after.starts_with('}'));
                    if !is_pattern
                        && in_return_pos
                        && !is_dotted_key_template(&lit)
                        && looks_like_words(&lit)
                    {
                        out.push(lit);
                    }
                    i = end;
                    continue;
                }
            }
            i += 1;
        }
        out
    }

    /// Extract string-returning helper functions and their built literals from `code`.
    fn extract_helper_fns(file_path: &str, code: &str) -> Vec<HelperFn> {
        let mut out = Vec::new();
        let bytes = code.as_bytes();
        let stem = file_module_stem(file_path);
        let mut i = 0usize;
        while i < bytes.len() {
            if skip_non_code_at(bytes, &mut i) {
                continue;
            }
            let at_fn = code[i..].starts_with("fn")
                && (i == 0 || !is_ident_byte(bytes[i - 1]))
                && bytes.get(i + 2).is_some_and(|b| b.is_ascii_whitespace());
            if !at_fn {
                i += 1;
                continue;
            }
            let mut j = i + 2;
            skip_ws(bytes, &mut j);
            let name_start = j;
            while j < bytes.len() && is_ident_byte(bytes[j]) {
                j += 1;
            }
            let name = &code[name_start..j];
            if name.is_empty() {
                i += 2;
                continue;
            }
            skip_ws(bytes, &mut j);
            skip_generics(bytes, &mut j);
            skip_ws(bytes, &mut j);
            let Some(params) = balanced_delimited_code(&code[j..], b'(', b')') else {
                i = j;
                continue;
            };
            let is_method = helper_params_are_method(params);
            j += params.len() + 2;
            let sig_start = j;
            let mut brace_at = None;
            while j < bytes.len() {
                if skip_non_code_at(bytes, &mut j) {
                    continue;
                }
                if bytes[j] == b';' {
                    break;
                }
                if bytes[j] == b'{' {
                    brace_at = Some(j);
                    break;
                }
                j += 1;
            }
            let Some(brace) = brace_at else {
                i = j + 1;
                continue;
            };
            let sig = &code[sig_start..brace];
            let Some((_, ret_tail)) = sig.split_once("->") else {
                i = brace + 1;
                continue;
            };
            let ret = ret_tail.split("where").next().unwrap_or(ret_tail).trim();
            if !is_text_return_type(ret) {
                i = brace + 1;
                continue;
            }
            let Some(body) = balanced_delimited_code(&code[brace..], b'{', b'}') else {
                i = brace + 1;
                continue;
            };
            let literals = helper_body_user_visible_literals(body);
            if !literals.is_empty() {
                out.push(HelperFn {
                    file: file_path.to_owned(),
                    stem: stem.clone(),
                    name: name.to_owned(),
                    is_method,
                    literals,
                });
            }
            i = brace + 1;
        }
        out
    }

    fn helper_matches_call(
        file_path: &str,
        code: &str,
        sep: &str,
        qualifier: &str,
        ident: &str,
        helper: &HelperFn,
    ) -> bool {
        if helper.name != ident {
            return false;
        }
        match sep {
            "." => {
                helper.is_method
                    && (helper.file == file_path
                        || same_dir(file_path, &helper.file)
                        || (!helper.stem.is_empty() && code.contains(&helper.stem)))
            }
            "::" => {
                !helper.is_method
                    && ((qualifier == "Self" && helper.file == file_path)
                        || helper.stem == qualifier)
            }
            _ => !helper.is_method && helper.file == file_path,
        }
    }

    fn is_catalog_lookup_call(ident: &str) -> bool {
        matches!(ident, "t" | "lookup" | "plural_format" | "get")
    }

    /// Scan a UI call's argument expression for helper functions that build user-visible text.
    fn ui_call_helper_excerpts(
        file_path: &str,
        code: &str,
        call: &str,
        arg: &str,
        helpers: &[HelperFn],
    ) -> Vec<String> {
        let mut found = Vec::new();
        let bytes = arg.as_bytes();
        let mut i = 0usize;
        let mut depth = 0usize;
        while i < bytes.len() {
            if skip_non_code_at(bytes, &mut i) {
                continue;
            }
            if depth == 0 && bytes[i] == b'|' && bytes.get(i + 1) != Some(&b'|') {
                break;
            }
            match bytes[i] {
                b'(' | b'{' | b'[' => {
                    depth += 1;
                    i += 1;
                    continue;
                }
                b')' | b'}' | b']' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                    continue;
                }
                _ => {}
            }
            if is_ident_byte(bytes[i]) {
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let ident = &arg[start..i];
                let mut k = i;
                let is_macro = bytes.get(k) == Some(&b'!');
                if is_macro {
                    k += 1;
                }
                skip_ws(bytes, &mut k);
                if bytes.get(k) == Some(&b'(') {
                    if is_catalog_lookup_call(ident)
                        && let Some(inner) = balanced_delimited_code(&arg[k..], b'(', b')')
                    {
                        i = k + inner.len() + 2;
                        continue;
                    }
                    if !is_macro {
                        let before = arg[..start].trim_end();
                        let (sep, qualifier) = if before.ends_with('.') {
                            (".", "")
                        } else if let Some(prefix) = before.strip_suffix("::") {
                            let q = prefix
                                .trim_end()
                                .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                                .next()
                                .unwrap_or("");
                            ("::", q)
                        } else {
                            ("", "")
                        };
                        let mut matched: Vec<&HelperFn> = helpers
                            .iter()
                            .filter(|h| {
                                helper_matches_call(file_path, code, sep, qualifier, ident, h)
                            })
                            .collect();
                        if sep.is_empty() && matched.is_empty() {
                            matched = helpers
                                .iter()
                                .filter(|h| {
                                    !h.is_method
                                        && h.name == ident
                                        && (same_dir(file_path, &h.file)
                                            || code.contains(&format!("::{ident}")))
                                })
                                .collect();
                        }
                        if let Some(helper) = matched.first()
                            && let Some(lit) = helper.literals.first()
                        {
                            let short: String = lit.chars().take(48).collect();
                            found.push(format!("{call}{ident}(...): \"{short}\""));
                        }
                    }
                }
                continue;
            }
            i += 1;
        }
        found
    }

    fn file_ui_literal_excerpts_in(
        file_path: &str,
        code: &str,
        helpers: &[HelperFn],
    ) -> Vec<String> {
        let mut found = Vec::new();
        for call in UI_TEXT_CALLS {
            let mut rest: &str = code;
            while let Some(at) = rest.find(call) {
                let after = &rest[at + call.len()..];
                for lit in user_visible_literals_after_call(after) {
                    if looks_like_words(&lit) {
                        let short: String = lit.chars().take(48).collect();
                        found.push(format!("{call}\"{short}\""));
                    }
                }
                if let Some(arg) = balanced_delimited_code(&rest[at + call.len() - 1..], b'(', b')')
                {
                    found.extend(ui_call_helper_excerpts(file_path, code, call, arg, helpers));
                }
                rest = &rest[at + call.len()..];
            }
        }
        let mut rest: &str = code;
        const WINDOW: &str = "Window::new(";
        while let Some(at) = rest.find(WINDOW) {
            let after = &rest[at + WINDOW.len()..];
            if first_string_literal(after).is_some() {
                found.push("Window::new(\"…\")".to_string());
            }
            rest = &rest[at + WINDOW.len()..];
        }
        found
    }

    /// User-visible string literals in production code, for a whole file.
    pub fn file_ui_literal_excerpts(source: &str) -> Vec<String> {
        let code = without_cfg_test_items(source);
        let helpers = extract_helper_fns("", &code);
        file_ui_literal_excerpts_in("", &code, &helpers)
    }

    /// The `file function` pairs listed in `strings/converted-fns.txt`.
    pub fn converted_fns() -> Vec<(String, String)> {
        super::CONVERTED_FNS
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let mut words = l.split_whitespace();
                Some((words.next()?.to_string(), words.next()?.to_string()))
            })
            .collect()
    }

    /// The text of `fn name(...) { ... }` in `source`, braces matched while
    /// skipping string literals.
    pub fn fn_body<'a>(source: &'a str, name: &str) -> Option<&'a str> {
        let needle = format!("fn {name}(");
        let start = source.find(&needle)?;
        let rest = &source[start..];
        let bytes = rest.as_bytes();
        let mut depth = 0usize;
        let mut opened = false;
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' {
                        if bytes[i] == b'\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                b'{' => {
                    depth += 1;
                    opened = true;
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if opened && depth == 0 {
                        return Some(&rest[..=i]);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Each place in `body` where a text call is given a string literal.
    pub fn literal_violations(body: &str) -> Vec<String> {
        let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        let mut found = Vec::new();
        for call in TEXT_CALLS {
            let pattern = format!("{call}\"");
            let mut from = 0;
            while let Some(at) = compact[from..].find(&pattern) {
                let begin = from + at;
                let end = (begin + pattern.len() + 24).min(compact.len());
                let end = (end..=compact.len())
                    .find(|e| compact.is_char_boundary(*e))
                    .unwrap_or(compact.len());
                found.push(compact[begin..end].to_string());
                from = begin + pattern.len();
            }
        }
        found
    }

    /// Places in `source` that build a plural by hand: `== 1 {` followed by
    /// `""` or `"s"`, or the text `(s)` inside a string. Each hit is a short
    /// excerpt. Use `Catalog::plural` instead.
    pub fn plural_s_violations(source: &str) -> Vec<String> {
        let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
        let mut found = Vec::new();
        for pattern in ["==1{\"\"", "==1{\"s\""] {
            let mut from = 0;
            while let Some(at) = compact[from..].find(pattern) {
                found.push(format!("`{pattern}`"));
                from += at + pattern.len();
            }
        }
        let (mut in_string, mut escaped) = (false, false);
        let chars: Vec<char> = source.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                } else if c == '('
                    && chars.get(i + 1) == Some(&'s')
                    && chars.get(i + 2) == Some(&')')
                {
                    found.push("`(s)` in a string".to_string());
                }
            } else if c == '\'' && chars.get(i + 2) == Some(&'\'') {
                i += 2;
            } else if c == '"' {
                in_string = true;
            }
            i += 1;
        }
        found
    }

    /// Every key named in a `t!("key"...)` call in `source`.
    pub fn referenced_keys(source: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find("t!(\"") {
            let after = &rest[at + 4..];
            let preceded_by_ident = rest[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            if let Some(end) = after.find('"')
                && !preceded_by_ident
            {
                keys.push(after[..end].to_string());
            }
            rest = after;
        }
        keys
    }

    /// `t!` keys in ui sources that `english_keys` does not list, and any
    /// user-visible string literal outside the catalog. Stories under `e2e/`
    /// are skipped.
    pub fn catalog_problems(
        english_keys: &std::collections::BTreeSet<String>,
        files: &[(String, String)],
    ) -> Vec<String> {
        let mut out = Vec::new();
        let stripped: Vec<(&str, String)> = files
            .iter()
            .filter(|(file, _)| !file.starts_with("e2e/"))
            .map(|(file, source)| (file.as_str(), without_cfg_test_items(source)))
            .collect();
        let mut helpers = Vec::new();
        for (file, code) in &stripped {
            helpers.extend(extract_helper_fns(file, code));
        }
        for (file, code) in &stripped {
            let source = files
                .iter()
                .find(|(name, _)| name == file)
                .map_or("", |(_, s)| s.as_str());
            for key in referenced_keys(source) {
                if !english_keys.contains(&key) {
                    out.push(format!("{file}: key `{key}` is not in en.json"));
                }
            }
            for hit in file_ui_literal_excerpts_in(file, code, &helpers) {
                out.push(format!(
                    "{file}: literal text outside the catalog near `{hit}`"
                ));
            }
        }
        out
    }

    /// String literals inside converted functions listed in converted-fns.txt.
    pub fn converted_function_problems(files: &[(String, String)]) -> Vec<String> {
        let mut out = Vec::new();
        for (file, function) in converted_fns() {
            let Some((_, source)) = files.iter().find(|(name, _)| *name == file) else {
                out.push(format!("converted-fns.txt names missing file {file}"));
                continue;
            };
            let Some(body) = fn_body(source, &function) else {
                out.push(format!(
                    "converted-fns.txt names missing fn {file} {function}"
                ));
                continue;
            };
            for hit in literal_violations(body) {
                out.push(format!(
                    "{file} fn {function}: literal text outside the catalog near `{hit}`"
                ));
            }
        }
        out
    }

    /// Problems in the ui-egui sources, one line each: unknown keys, any
    /// user-visible string literal outside the catalog, and string literals
    /// inside converted functions. `english_json` is the contents of
    /// `strings/en.json`. `files` is `(file name, source)`.
    pub fn problems(english_json: &str, files: &[(String, String)]) -> Vec<String> {
        let english: std::collections::BTreeSet<String> = super::parse_json(english_json)
            .0
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        catalog_problems(&english, files)
            .into_iter()
            .chain(converted_function_problems(files))
            .collect()
    }
}

#[cfg(test)]
mod area_tests {
    use super::*;

    /// Every `t!` key used inside `fns` (`file function` pairs under
    /// crates/ui-egui/src) exists in en.json.
    fn keys_exist(fns: &[(&str, &str)]) -> Result<(), String> {
        let english: BTreeSet<String> = parse_json(ENGLISH).0.into_iter().map(|(k, _)| k).collect();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-egui/src");
        for (file, function) in fns {
            let text = std::fs::read_to_string(src.join(file)).map_err(|e| e.to_string())?;
            let body = scan::fn_body(&text, function)
                .ok_or_else(|| format!("{file}: no fn {function}"))?;
            for key in scan::referenced_keys(body) {
                assert!(english.contains(&key), "{file} {function}: key {key}");
            }
        }
        Ok(())
    }

    /// Inline `s` plurals and `(s)` markers are forbidden in ui-egui sources.
    #[test]
    fn the_ui_source_has_no_inline_plural_s() -> Result<(), String> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-egui/src");
        let mut violations = Vec::new();
        let mut stack = vec![src.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let hits = scan::plural_s_violations(&text).len();
                    if hits > 0 {
                        let name = path.strip_prefix(&src).map_err(|e| e.to_string())?;
                        violations.push(format!(
                            "{} {hits}",
                            name.to_string_lossy().replace('\\', "/")
                        ));
                    }
                }
            }
        }
        if violations.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "hand-built plurals in ui-egui (use Catalog::plural): {violations:?}"
            ))
        }
    }

    #[test]
    fn converted_ui_plurals_show_one_and_two_items_in_english() -> Result<(), String> {
        let english = Catalog::english();
        assert_eq!(english.plural("library.browser.set_len.parts", 1), "1 part");
        assert_eq!(
            english.plural("library.browser.set_len.parts", 2),
            "2 parts"
        );
        assert_eq!(
            plural_format(
                &english,
                "manufacture.plot_viewer.loaded",
                1,
                &[("count", "1"), ("folder", "tmp")]
            ),
            "Loaded 1 layer file from tmp"
        );
        assert_eq!(
            plural_format(
                &english,
                "manufacture.plot_viewer.loaded",
                2,
                &[("count", "2"), ("folder", "tmp")]
            ),
            "Loaded 2 layer files from tmp"
        );
        assert_eq!(
            plural_format(
                &english,
                "manufacture.plot_viewer.drill_tool",
                1,
                &[("tool", "1"), ("diameter", "0.500"), ("count", "1"),]
            ),
            "T1 · 0.500 mm · 1 hit"
        );
        assert_eq!(
            plural_format(
                &english,
                "manufacture.plot_viewer.drill_tool",
                2,
                &[("tool", "1"), ("diameter", "0.500"), ("count", "2"),]
            ),
            "T1 · 0.500 mm · 2 hits"
        );
        assert_eq!(
            plural_format(
                &english,
                "settings.reference_image.traced",
                1,
                &[("count", "1"), ("target", "Front silk")]
            ),
            "Traced 1 outline to Front silk"
        );
        assert_eq!(
            plural_format(
                &english,
                "settings.reference_image.traced",
                2,
                &[("count", "2"), ("target", "Front silk")]
            ),
            "Traced 2 outlines to Front silk"
        );
        let ui_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-egui/src");
        let plot =
            std::fs::read_to_string(ui_src.join("plot_viewer.rs")).map_err(|e| e.to_string())?;
        for helper in ["loaded_layers_message", "drill_tool_message"] {
            let calls = scan::plural_message_helper_calls(&plot, helper);
            assert!(
                calls >= 1,
                "plot_viewer.rs must call {helper} for plural messages (found {calls} call sites outside its definition)"
            );
        }
        let reference = std::fs::read_to_string(ui_src.join("reference_panel.rs"))
            .map_err(|e| e.to_string())?;
        let traced = scan::plural_message_helper_calls(&reference, "traced_outline_message");
        assert!(
            traced >= 1,
            "reference_panel.rs must call traced_outline_message for plural messages (found {traced} call sites outside its definition)"
        );
        Ok(())
    }

    #[test]
    fn impedance_and_reference_panels_take_units_and_status_from_the_catalog() -> Result<(), String>
    {
        let ui_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-egui/src");
        let imp = std::fs::read_to_string(ui_src.join("impedance_panel.rs"))
            .map_err(|e| e.to_string())?;
        for needle in [".suffix(\" ohm\")", "track.tune_length · committed"] {
            if imp.contains(needle) {
                return Err(format!("impedance_panel.rs still contains `{needle}`"));
            }
        }
        let reference = std::fs::read_to_string(ui_src.join("reference_panel.rs"))
            .map_err(|e| e.to_string())?;
        if reference.contains(".suffix(\" mm/px\")") {
            return Err("reference_panel.rs still contains `.suffix(\" mm/px\")`".into());
        }
        let english = Catalog::english();
        for key in ["unit.ohm", "unit.mm_per_px"] {
            assert!(english.defines(key), "en.json must define {key}");
        }
        Ok(())
    }

    #[test]
    fn the_guard_fails_on_a_string_that_builds_a_plural_with_an_inline_s() {
        let bad = r#"format!("{} item{}", n, if n == 1 { "" } else { "s" })"#;
        assert_eq!(scan::plural_s_violations(bad).len(), 1);
        let bad = r#"let m = "Loaded {} file(s)";"#;
        assert_eq!(scan::plural_s_violations(bad).len(), 1);
        let fine = r#"let x = Some(s); if n == 1 { one() } else { other() }"#;
        assert!(scan::plural_s_violations(fine).is_empty());
    }

    #[test]
    fn every_key_used_by_board_layout_exists() -> Result<(), String> {
        keys_exist(&[
            ("layers_tree.rs", "layers_tab"),
            ("lib.rs", "stackup_section"),
            ("lib.rs", "holes_section"),
            ("lib.rs", "fiducials_section"),
            ("lib.rs", "footer"),
            ("lib.rs", "tool_strip"),
            ("lib.rs", "draw_tool_options"),
            ("lib.rs", "tool_hint"),
            ("lib.rs", "inspector"),
            ("canvas.rs", "canvas"),
            ("canvas.rs", "paint_board"),
            ("canvas.rs", "canvas_click"),
            ("board3d.rs", "show"),
        ])
    }

    #[test]
    fn every_key_used_by_schematic_exists() -> Result<(), String> {
        keys_exist(&[
            ("lib.rs", "nets_tab"),
            ("lib.rs", "object_detail_rows"),
            ("lib.rs", "type_note"),
            ("lib.rs", "empty_state"),
            ("canvas.rs", "paint_schematic"),
        ])
    }

    #[test]
    fn every_key_used_by_library_exists() -> Result<(), String> {
        keys_exist(&[
            ("library.rs", "request"),
            ("library.rs", "search"),
            ("library.rs", "poll"),
            ("library.rs", "collection_browser"),
            ("library.rs", "library_preview"),
            ("authoring.rs", "library_editor"),
            ("authoring.rs", "project_library"),
            ("authoring.rs", "library_new_item_buttons"),
            ("authoring.rs", "graphic"),
            ("authoring.rs", "add_graphic"),
            ("lib.rs", "browser"),
            ("lib.rs", "library_starter_symbols"),
            ("library_quality.rs", "quality_badge"),
            ("library_quality.rs", "refresh_footprint_quality"),
        ])
    }

    #[test]
    fn every_key_used_by_rules_exists() -> Result<(), String> {
        keys_exist(&[
            ("analyze/rules.rs", "analyze_rule_sets_center"),
            ("analyze/rules.rs", "analyze_rule_sets_properties"),
            ("analyze/rules.rs", "board_areas_section"),
            ("rules_fab.rs", "fab_rules_section"),
            ("rules_fab.rs", "class_pair_section"),
            ("lib.rs", "param_help"),
            ("lib.rs", "field_help"),
        ])
    }

    #[test]
    fn every_key_used_by_checks_exists() -> Result<(), String> {
        keys_exist(&[
            ("lib.rs", "checks_view"),
            ("lib.rs", "human_code"),
            ("lib.rs", "custom_heading"),
            ("lib.rs", "custom_measure_line"),
            ("lib.rs", "empty_state"),
        ])
    }

    #[test]
    fn file_ui_literal_excerpts_finds_a_sample_literal() {
        let hits = scan::file_ui_literal_excerpts(r#"ui.label("Rows");"#);
        assert!(
            hits.iter().any(|h| h.contains("Rows")),
            "expected a literal excerpt, got {hits:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_catch_menu_button_caption_and_suffix() {
        let menu_hits =
            scan::file_ui_literal_excerpts(r#"ui.menu_button("Recent projects", |ui| {});"#);
        assert!(
            menu_hits.iter().any(|h| h.contains("Recent")),
            "menu_button: {menu_hits:?}"
        );

        let caption_hits =
            scan::file_ui_literal_excerpts(r#"ui.label(fonts::caption("Section caption text"));"#);
        assert!(
            caption_hits.iter().any(|h| h.contains("Section")),
            "fonts::caption: {caption_hits:?}"
        );

        let suffix_hits = scan::file_ui_literal_excerpts(
            r#"ui.add(egui::DragValue::new(&mut v).suffix(" mm"));"#,
        );
        assert!(
            suffix_hits
                .iter()
                .any(|h| h.contains(" mm") || h.contains("suffix")),
            "suffix: {suffix_hits:?}"
        );
    }

    #[test]
    fn plural_message_helper_calls_skips_the_definition_and_test_only_code() {
        let sample = r#"
pub fn loaded_layers_message(catalog: &Catalog) -> String { String::new() }
fn show(catalog: &Catalog) {
    let _ = loaded_layers_message(catalog, 1, "tmp");
}
#[cfg(test)]
mod plural_tests {
    fn t() { let _ = loaded_layers_message(&c, 2, "x"); }
}
"#;
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            1
        );
        let only_def = "pub fn loaded_layers_message(c: &C) -> String { String::new() }\n";
        assert_eq!(
            scan::plural_message_helper_calls(only_def, "loaded_layers_message"),
            0
        );
    }

    #[test]
    fn helper_name_in_line_comment_is_not_counted() {
        let sample = "// loaded_layers_message(catalog)\nlet x = 0;\n";
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            0
        );
    }

    #[test]
    fn helper_name_in_block_comment_is_not_counted() {
        let sample = "/* loaded_layers_message(catalog) */\nlet x = 0;\n";
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            0
        );
    }

    #[test]
    fn helper_name_in_string_literal_is_not_counted() {
        let sample = r#"let s = "loaded_layers_message(";"#;
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            0
        );
    }

    #[test]
    fn real_call_on_line_with_trailing_comment_is_still_counted() {
        let sample =
            "let _ = loaded_layers_message(catalog, 1, \"tmp\"); // loaded_layers_message(x)\n";
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            1
        );
    }

    #[test]
    fn letter_digit_or_underscore_before_name_is_not_counted() {
        let sample = r#"
fn demo() {
    let _ = xhelper(1);
    let _ = _helper(2);
    let _ = helper(3);
}
"#;
        assert_eq!(scan::plural_message_helper_calls(sample, "helper"), 1);
    }

    #[test]
    fn bare_path_and_method_helper_calls_still_counted() {
        let sample = r#"
fn demo() {
    let _ = helper(1);
    let _ = msg::helper(2);
    let _ = ctx.helper(3);
}
"#;
        assert_eq!(scan::plural_message_helper_calls(sample, "helper"), 3);
    }

    #[test]
    fn longer_name_ending_in_helper_name_is_not_counted() {
        let sample = r#"
fn demo() {
    let _ = not_loaded_layers_message(c);
    let _ = loaded_layers_message(c, 1, "x");
}
"#;
        assert_eq!(
            scan::plural_message_helper_calls(sample, "loaded_layers_message"),
            1
        );
    }

    #[test]
    fn without_cfg_test_items_keeps_ui_after_an_early_test_mod() {
        let sample = r#"
#[cfg(test)]
mod early;
fn demo(ui: &u8) {
    ui.label("Pick up where you left off");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("Pick up where you left off"));
        assert!(!stripped.contains("mod early"));
    }

    #[test]
    fn without_cfg_test_items_drops_an_inline_test_module() {
        let sample = r#"
ui.label("Save the board");
#[cfg(test)] mod t { fn f() { ui.label("In a test"); } }
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("Save the board"));
        assert!(!stripped.contains("In a test"));
    }

    #[test]
    fn without_cfg_test_items_keeps_ui_after_a_test_only_struct_field() {
        let sample = r#"
struct Row {
    #[cfg(test)]
    fixture: u8,
    title: &'static str,
}
fn demo(ui: &u8) {
    ui.label("Still scanned");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("title"));
        assert!(stripped.contains("Still scanned"));
        assert!(!stripped.contains("fixture"));
    }

    #[test]
    fn unmatched_open_paren_in_string_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    let _ = "still open (";
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("still open"));
    }

    #[test]
    fn unmatched_open_bracket_in_string_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    let _ = "still open [";
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
    }

    #[test]
    fn unmatched_open_brace_in_string_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    let _ = "still open {";
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
    }

    #[test]
    fn unmatched_open_in_character_literal_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    let _ = '(';
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
    }

    #[test]
    fn unmatched_open_in_line_comment_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    // still open (
    let _ = 1;
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
    }

    #[test]
    fn unmatched_open_in_block_comment_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    /* still open ( */
    let _ = 1;
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
    }

    #[test]
    fn unmatched_closing_in_string_does_not_end_skip_early() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    let _ = "}";
    ui.label("test only literal");
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("test only literal"));
    }

    #[test]
    fn unmatched_closing_in_comment_does_not_end_skip_early() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    // fake }
    ui.label("test only literal");
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("test only literal"));
    }

    #[test]
    fn lifetime_is_not_treated_as_character_literal() {
        let sample = r#"
#[cfg(test)]
fn fixture<'a>(value: &'a str) {
    ui.label("test only literal");
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("test only literal"));
    }

    #[test]
    fn raw_string_brackets_do_not_change_nesting() {
        let sample = r##"
#[cfg(test)]
fn fixture() {
    let _ = r#"contains [ ( { not code"#;
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"##;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("contains"));
    }

    #[test]
    fn backslash_continued_string_in_cfg_test_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    assert!(ok, "first part \
        second part");
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("second part"));
    }

    #[test]
    fn multiline_raw_string_in_cfg_test_keeps_following_production_line() {
        let sample = r##"
#[cfg(test)]
fn fixture() {
    let _ = r#"line one
still open ("#;
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"##;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("still open"));
    }

    #[test]
    fn cfg_test_const_with_multiline_raw_string_does_not_end_skip_on_string_line() {
        let sample = r##"
#[cfg(test)]
const SAMPLE: &str = r#"fn demo(ui: &u8) {
    ui.label("first");
    ui.label("test only literal");
}"#;
fn prod() {}
"##;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("fn prod"));
        assert!(!stripped.contains("test only literal"));
        assert!(!stripped.contains("first"));
    }

    #[test]
    fn non_ascii_char_literal_in_cfg_test_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    assert_eq!(c, '→');
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("assert_eq"));
    }

    #[test]
    fn unicode_escape_char_literal_in_cfg_test_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    f('\u{2014}');
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("\\u{2014}"));
    }

    #[test]
    fn hex_escape_char_literal_in_cfg_test_keeps_following_production_line() {
        let sample = r#"
#[cfg(test)]
fn fixture() {
    f('\x7f');
}
fn prod(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(stripped.contains("production literal"));
        assert!(!stripped.contains("\\x7f"));
    }

    #[test]
    fn without_cfg_test_items_strips_ui_inside_a_multiline_test_fn_signature() {
        let sample = r#"
#[cfg(test)]
fn fixture(
    first: u8,
    second: u8,
) {
    ui.label("test only literal");
}
fn page(ui: &u8) {
    ui.label("production literal");
}
"#;
        let stripped = scan::without_cfg_test_items(sample);
        assert!(!stripped.contains("test only literal"));
        assert!(stripped.contains("production literal"));
        let hits = scan::file_ui_literal_excerpts(sample);
        assert!(
            hits.iter().any(|h| h.contains("production literal")),
            "expected production UI literal, got {hits:?}"
        );
        assert!(
            !hits.iter().any(|h| h.contains("test only literal")),
            "test-only UI literal must not be scanned: {hits:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_finds_literals_inside_format() {
        let hits = scan::file_ui_literal_excerpts(r#"ui.label(format!("Min track {v:.3} mm"));"#);
        assert!(
            hits.iter().any(|h| h.contains("Min track")),
            "format! templates should be scanned: {hits:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_skips_t_keys_after_a_format_template() {
        let hits = scan::file_ui_literal_excerpts(
            r#"ui.add(egui::DragValue::new(&mut v).suffix(format!(" {}", t!("unit.mm"))));"#,
        );
        assert!(
            hits.is_empty(),
            "catalog keys inside format! should not count as literals: {hits:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_finds_literals_in_format_arguments() {
        let suffix = scan::file_ui_literal_excerpts(
            r#"ui.add(egui::DragValue::new(&mut v).suffix(format!(" {}", "items")));"#,
        );
        assert!(
            suffix.iter().any(|h| h.contains("items")),
            "suffix format! word argument should be scanned: {suffix:?}"
        );
        let label = scan::file_ui_literal_excerpts(r#"ui.label(format!("{}", "Enabled"));"#);
        assert!(
            label.iter().any(|h| h.contains("Enabled")),
            "label format! word argument should be scanned: {label:?}"
        );
        let button =
            scan::file_ui_literal_excerpts(r#"ui.button(format!("{} {}", "Open", name));"#);
        assert!(
            button.iter().any(|h| h.contains("Open")),
            "button format! word argument should be scanned: {button:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_finds_literals_in_nested_format() {
        let nested =
            scan::file_ui_literal_excerpts(r#"ui.label(format!("{}", format!("Enabled {n}")));"#);
        assert!(
            nested.iter().any(|h| h.contains("Enabled")),
            "nested format! templates should be scanned: {nested:?}"
        );
        let branch = scan::file_ui_literal_excerpts(
            r#"ui.button(format!("{}{}", name, if many { format!(" and {n} others") } else { String::new() }));"#,
        );
        assert!(
            branch.iter().any(|h| h.contains(" and ")),
            "format! inside format! args should be scanned: {branch:?}"
        );
    }

    #[test]
    fn file_ui_literal_excerpts_after_early_test_mod_sees_later_ui() {
        let sample = r#"
#[cfg(test)]
mod early;
fn page(ui: &u8) {
    ui.label("Pick up where you left off");
    egui::Window::new("Recovery");
}
"#;
        let hits = scan::file_ui_literal_excerpts(sample);
        assert!(
            hits.iter().any(|h| h.contains("Pick up")),
            "expected a label literal after an early test mod, got {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.contains("Window::new")),
            "expected a window title literal, got {hits:?}"
        );
    }

    #[test]
    fn scanner_fails_on_helper_built_user_visible_string() {
        let same_file = r#"
fn range_caption(min: f64, max: f64) -> String {
    format!("{min:.0} to {max:.0} Hz")
}
fn draw_plot(ui: &mut egui::Ui) {
    ui.label(egui::RichText::new(range_caption(1000.0, 100000000.0)).weak());
}
"#;
        let single_hits = scan::file_ui_literal_excerpts(same_file);
        assert!(
            single_hits.iter().any(|h| h.contains("range_caption")),
            "same-file helper-built text should be flagged: {single_hits:?}"
        );

        let files = vec![
            (
                "plot/axis.rs".into(),
                r#"
impl AxisConfig {
    pub(crate) fn range_caption(&self) -> String {
        format!("{:.0} to {:.0} {}", self.min, self.max, self.label)
    }
}
"#
                .into(),
            ),
            (
                "plot/mod.rs".into(),
                r#"
pub(crate) mod axis;
pub(crate) fn draw_plot(ui: &mut Ui, state: &mut PlotState) {
    ui.label(egui::RichText::new(state.x_axis.range_caption()).weak());
}
"#
                .into(),
            ),
        ];
        let problems = scan::problems(ENGLISH, &files);
        assert!(
            problems
                .iter()
                .any(|line| line.contains("plot/mod.rs") && line.contains("range_caption")),
            "cross-file helper-built text should fail scan::problems: {problems:?}"
        );

        let clean_files = vec![
            (
                "plot/axis.rs".into(),
                r#"
impl AxisConfig {
    pub(crate) fn range_caption(&self) -> String {
        t!(
            "sheet.sim.plot.axis_range",
            min = format!("{:.0}", self.min),
            max = format!("{:.0}", self.max),
            unit = self.label.as_str()
        )
    }
}
"#
                .into(),
            ),
            (
                "plot/mod.rs".into(),
                r#"
pub(crate) mod axis;
pub(crate) fn draw_plot(ui: &mut Ui, state: &mut PlotState) {
    ui.label(egui::RichText::new(state.x_axis.range_caption()).weak());
}
"#
                .into(),
            ),
        ];
        let english_keys: BTreeSet<String> =
            parse_json(ENGLISH).0.into_iter().map(|(k, _)| k).collect();
        let clean = scan::catalog_problems(&english_keys, &clean_files);
        assert!(
            clean.is_empty(),
            "catalog-backed helper should pass scan::catalog_problems: {clean:?}"
        );
    }

    #[test]
    fn problems_checks_converted_fn_literal_violations() {
        let files = vec![(
            "lib.rs".into(),
            r#"
fn inspector(ui: &mut egui::Ui) {
    ui.label("width outside catalog");
}
"#
            .into(),
        )];
        let out = scan::problems(ENGLISH, &files);
        assert!(
            out.iter()
                .any(|line| line.contains("fn inspector") && line.contains("literal")),
            "converted-fns bodies should be checked: {out:?}"
        );
    }

    #[test]
    fn every_key_used_by_settings_exists() -> Result<(), String> {
        keys_exist(&[("lib.rs", "settings_tab"), ("lib.rs", "shortcuts")])
    }

    #[test]
    fn every_key_used_by_docks_exists() -> Result<(), String> {
        keys_exist(&[
            ("lib.rs", "dock_frame"),
            ("workbench_dock.rs", "doc_title"),
            ("workbench_dock.rs", "doc_tip"),
            ("lib.rs", "builds_tab"),
            ("lib.rs", "shortcut_rows"),
            ("lib.rs", "command_tip"),
        ])
    }

    fn contributing_build_report_template(text: &str) -> Result<&str, String> {
        const OPEN: &str = "Do not repeat it in an issue comment. Format:\n\n```markdown\n";
        let start = text
            .find(OPEN)
            .ok_or_else(|| "CONTRIBUTING.md missing build report template opener".to_string())?
            + OPEN.len();
        let rest = &text[start..];
        let end = rest
            .find("\n```\n")
            .ok_or_else(|| "CONTRIBUTING.md missing build report template closer".to_string())?;
        Ok(&rest[..end])
    }

    #[test]
    fn build_report_docs_name_en_json_not_en_txt() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CONTRIBUTING.md");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read CONTRIBUTING.md: {e}"))?;
        if !text.contains("crates/text/strings/en.json") || !text.contains("not `en.txt`") {
            return Err("CONTRIBUTING should name en.json and warn against en.txt".to_string());
        }
        let template = contributing_build_report_template(&text)?;
        if template.contains("crates/text/strings/en.json") || template.contains("not `en.txt`") {
            return Err(
                "en.json guidance must sit outside the build report template fence".to_string(),
            );
        }
        Ok(())
    }

    #[test]
    fn review_follow_ups_name_about_and_rules_done_destinations() -> Result<(), String> {
        let about = lookup("about.close.tip", &[]);
        if !about.contains("About window") || !about.contains("design") {
            return Err(format!(
                "about.close.tip should name the About window and the design: {about}"
            ));
        }
        let done = lookup("rules.dialog.done.tip", &[]);
        if !done.contains("design") {
            return Err(format!(
                "rules.dialog.done.tip should say where return goes: {done}"
            ));
        }
        Ok(())
    }

    #[test]
    fn every_key_used_by_library_header_generator_exists() -> Result<(), String> {
        keys_exist(&[("library_dock_header.rs", "dock_header_panel")])
    }

    #[test]
    fn about_close_tip_french_uses_infinitive() {
        let french = Catalog::english().with_language("fr", FRENCH_FR);
        assert_eq!(
            french.get("about.close.tip"),
            "Fermer la fenêtre À propos et revenir à la conception."
        );
    }

    #[test]
    fn rules_dialog_done_tip_french_uses_infinitive() {
        let french = Catalog::english().with_language("fr", FRENCH_FR);
        assert_eq!(
            french.get("rules.dialog.done.tip"),
            "Fermer cette fenêtre de règles et revenir à la conception."
        );
    }

    #[test]
    fn translated_close_tooltips_name_about_rules_window_and_design() -> Result<(), String> {
        struct LocaleCheck {
            tag: &'static str,
            blob: &'static str,
            about_window: &'static str,
            design: &'static str,
        }
        let locales = [
            LocaleCheck {
                tag: "de",
                blob: GERMAN_DE,
                about_window: "Über",
                design: "Design",
            },
            LocaleCheck {
                tag: "es",
                blob: SPANISH_ES,
                about_window: "Acerca",
                design: "diseño",
            },
            LocaleCheck {
                tag: "fr",
                blob: FRENCH_FR,
                about_window: "propos",
                design: "conception",
            },
        ];
        for locale in locales {
            let catalog = Catalog::english().with_language(locale.tag, locale.blob);
            let about = catalog.get("about.close.tip");
            if !about.contains(locale.about_window) || !about.contains(locale.design) {
                return Err(format!(
                    "about.close.tip in {} should name the About window and the design: {about}",
                    locale.tag
                ));
            }
            let done = catalog.get("rules.dialog.done.tip");
            if !done.contains(locale.design) {
                return Err(format!(
                    "rules.dialog.done.tip in {} should say where return goes: {done}",
                    locale.tag
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn english_reset_tip_mentions_disconnected_assistants_stay_disconnected() -> Result<(), String>
    {
        let tip = lookup("prefs.reset.tip", &[]);
        if !tip.to_ascii_lowercase().contains("disconnected") {
            return Err(format!(
                "prefs.reset.tip should say disconnected assistants stay disconnected: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn english_reset_tip_mentions_ai_apps_checkbox_keeps_value() -> Result<(), String> {
        let tip = lookup("prefs.reset.tip", &[]);
        let lower = tip.to_ascii_lowercase();
        if !lower.contains("checkbox") || !lower.contains("ai apps") {
            return Err(format!(
                "prefs.reset.tip should name the AI apps connection checkbox: {tip}"
            ));
        }
        if !lower.contains("keep") {
            return Err(format!(
                "prefs.reset.tip should say the AI apps checkbox keeps its value: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn english_reset_tip_still_mentions_tab_reset_and_kept_connections_and_keys()
    -> Result<(), String> {
        let tip = lookup("prefs.reset.tip", &[]);
        let lower = tip.to_ascii_lowercase();
        if !lower.contains("first starts") {
            return Err(format!(
                "prefs.reset.tip should describe resetting the tab to first start: {tip}"
            ));
        }
        if !lower.contains("connections") || !lower.contains("keys") {
            return Err(format!(
                "prefs.reset.tip should say saved assistant connections and keys stay: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn german_reset_tip_matches_english_meaning() -> Result<(), String> {
        let tip = Catalog::english()
            .with_language("de", GERMAN_DE)
            .get("prefs.reset.tip");
        if !tip.contains("getrennt") {
            return Err(format!(
                "prefs.reset.tip in de should say disconnected assistants stay disconnected: {tip}"
            ));
        }
        if !tip.contains("Kontrollkästchen") || !tip.contains("KI-Apps") {
            return Err(format!(
                "prefs.reset.tip in de should name the AI apps connection checkbox: {tip}"
            ));
        }
        if !tip.contains("Ausgangszustand") {
            return Err(format!(
                "prefs.reset.tip in de should describe tab reset to first start: {tip}"
            ));
        }
        if !tip.contains("Verbindungen") || !tip.contains("Schlüssel") {
            return Err(format!(
                "prefs.reset.tip in de should say saved connections and keys stay: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn spanish_reset_tip_matches_english_meaning() -> Result<(), String> {
        let tip = Catalog::english()
            .with_language("es", SPANISH_ES)
            .get("prefs.reset.tip");
        if !tip.contains("desconectados") {
            return Err(format!(
                "prefs.reset.tip in es should say disconnected assistants stay disconnected: {tip}"
            ));
        }
        if !tip.contains("casilla") || !tip.contains("IA") {
            return Err(format!(
                "prefs.reset.tip in es should name the AI apps connection checkbox: {tip}"
            ));
        }
        if !tip.contains("arranca") {
            return Err(format!(
                "prefs.reset.tip in es should describe tab reset to first start: {tip}"
            ));
        }
        if !tip.contains("conexiones") || !tip.contains("claves") {
            return Err(format!(
                "prefs.reset.tip in es should say saved connections and keys stay: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn french_reset_tip_matches_english_meaning() -> Result<(), String> {
        let tip = Catalog::english()
            .with_language("fr", FRENCH_FR)
            .get("prefs.reset.tip");
        if !tip.contains("déconnectés") {
            return Err(format!(
                "prefs.reset.tip in fr should say disconnected assistants stay disconnected: {tip}"
            ));
        }
        if !tip.contains("case") || !tip.contains("IA") {
            return Err(format!(
                "prefs.reset.tip in fr should name the AI apps connection checkbox: {tip}"
            ));
        }
        if !tip.contains("premier lancement") {
            return Err(format!(
                "prefs.reset.tip in fr should describe tab reset to first start: {tip}"
            ));
        }
        if !tip.contains("connexions") || !tip.contains("clés") {
            return Err(format!(
                "prefs.reset.tip in fr should say saved connections and keys stay: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn brazilian_portuguese_reset_tip_matches_english_meaning() -> Result<(), String> {
        let tip = Catalog::english()
            .with_language("pt-BR", PORTUGUESE_PT_BR)
            .get("prefs.reset.tip");
        if !tip.contains("desconectados") {
            return Err(format!(
                "prefs.reset.tip in pt-BR should say disconnected assistants stay disconnected: {tip}"
            ));
        }
        if !tip.contains("caixa") || !tip.contains("IA") {
            return Err(format!(
                "prefs.reset.tip in pt-BR should name the AI apps connection checkbox: {tip}"
            ));
        }
        if !tip.contains("primeira execução") {
            return Err(format!(
                "prefs.reset.tip in pt-BR should describe tab reset to first start: {tip}"
            ));
        }
        if !tip.contains("Conexões") || !tip.contains("chaves") {
            return Err(format!(
                "prefs.reset.tip in pt-BR should say saved connections and keys stay: {tip}"
            ));
        }
        Ok(())
    }

    #[test]
    fn every_key_used_by_dialogs_exists() -> Result<(), String> {
        keys_exist(&[
            ("lib.rs", "start_home"),
            ("lib.rs", "execute_palette_params"),
            ("lib.rs", "params_template"),
            ("lib.rs", "run"),
            ("lib.rs", "run_and_keep"),
            ("lib.rs", "tool_call"),
            ("lib.rs", "refusal_text"),
            ("editing.rs", "shift_click"),
            ("editing.rs", "move_selection"),
            ("editing.rs", "delete_selection"),
            ("editing.rs", "cut_selection"),
            ("editing.rs", "duplicate_selection"),
            ("editing.rs", "copy_selection"),
            ("editing.rs", "paste_last_copy_at"),
            ("editing.rs", "paste_text_at"),
            ("editing.rs", "paste_last_copy"),
            ("editing.rs", "measure_click"),
            ("editing.rs", "cleanup_tracks"),
            (
                "fabrication_export_confirm.rs",
                "fabrication_export_confirm_window",
            ),
            ("lib.rs", "write_make_files"),
            ("lib.rs", "write_uv_print_files"),
            ("lib.rs", "write_job_file"),
            ("lib.rs", "capture"),
        ])
    }
}
