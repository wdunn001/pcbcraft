//! The words of a datasheet, page by page, to test whether a value was really read there.
//!
//! # Rules
//! - A page with no words says nothing: a scanned page is neither proof nor disproof.
//! - Drawings print their numbers in pieces, so numbers are looked for one by one.
use super::draft::Span;

/// Two printed numbers closer than this are the same number.
const SAME_NUMBER: f64 = 1e-6;
/// Millimetres in one inch, for sheets that print inches first.
const MM_PER_INCH: f64 = 25.4;
/// Half a step of the third decimal of an inch, in millimetres: how far a rounded inch may be off.
const INCH_ROUNDING: f64 = 0.0127;

struct Page {
    /// Letters and digits only, lower case.
    letters: String,
    numbers: Vec<f64>,
}

/// The text of every page.
#[derive(Default)]
pub struct SheetText {
    pages: Vec<Page>,
}

impl std::fmt::Debug for SheetText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SheetText({} pages)", self.pages.len())
    }
}

/// Letters, digits and the signs that tell two pins apart (`IN+`, `IN-`).
fn letters(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\u{2013}' | '\u{2212}' | '\u{b1}' => Some('-'),
            '+' | '-' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn numbers(text: &str) -> Vec<f64> {
    let mut out = read_numbers(text);
    // Widely set digits come out of a file as `0 . 95` or `1 .45`; read them both ways.
    let joined = join_points(text);
    if joined.len() != text.len() {
        out.extend(read_numbers(&joined));
    }
    out
}

/// The text without the gaps beside a decimal point that sits between two digits.
fn join_points(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: Option<usize>| {
        i.and_then(|i| chars.get(i))
            .is_some_and(char::is_ascii_digit)
    };
    let gap = |i: Option<usize>| i.and_then(|i| chars.get(i)) == Some(&' ');
    let mut drop = vec![false; chars.len()];
    for (i, c) in chars.iter().enumerate() {
        if *c != '.' {
            continue;
        }
        let before = gap(i.checked_sub(1));
        let after = gap(Some(i + 1));
        let left = if before {
            i.checked_sub(2)
        } else {
            i.checked_sub(1)
        };
        let right = if after { i + 2 } else { i + 1 };
        // `4 . 95` is one number; `page 4. 95 parts` is not.
        if digit(left) && digit(Some(right)) && (before || !after) {
            for (at, is_gap) in [(i.wrapping_sub(1), before), (i + 1, after)] {
                if let (true, Some(d)) = (is_gap, drop.get_mut(at)) {
                    *d = true;
                }
            }
        }
    }
    chars
        .iter()
        .zip(&drop)
        .filter(|(_, d)| !**d)
        .map(|(c, _)| *c)
        .collect()
}

fn read_numbers(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut run = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            run.push(if c == ',' { '.' } else { c });
            continue;
        }
        if let Ok(n) = run.trim_matches('.').parse::<f64>() {
            out.push(n);
            // Inch drawings leave the zero out: `.050` reads as fifty thousandths.
            if run.starts_with('.')
                && let Ok(n) = run.trim_end_matches('.').parse::<f64>()
            {
                out.push(n);
            }
        }
        run.clear();
    }
    out
}

impl SheetText {
    /// Build from the plain text of each page, first page first.
    pub fn new<S: AsRef<str>>(pages: impl IntoIterator<Item = S>) -> Self {
        Self {
            pages: pages
                .into_iter()
                .map(|text| Page {
                    letters: letters(text.as_ref()),
                    numbers: numbers(text.as_ref()),
                })
                .collect(),
        }
    }

    /// Number of pages.
    pub fn len(&self) -> usize {
        self.pages.len()
    }

    /// True when no page was given.
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    fn page(&self, page: u32) -> Option<&Page> {
        self.pages
            .get((page as usize).checked_sub(1)?)
            .filter(|p| !p.letters.is_empty())
    }

    /// Whether every number of `span` is printed on `page`; `None` when the page has no words.
    pub fn has_numbers(&self, page: u32, span: &Span) -> Option<bool> {
        let page = self.page(page)?;
        Some(span.numbers().all(|n| {
            page.numbers
                .iter()
                .any(|p| (p - n).abs() < SAME_NUMBER || (p * MM_PER_INCH - n).abs() < INCH_ROUNDING)
        }))
    }

    /// Whether `words` is printed on `page`, ignoring spaces and case; `None` without page words.
    pub fn has_words(&self, page: u32, words: &str) -> Option<bool> {
        let wanted = letters(words);
        let page = self.page(page)?;
        Some(!wanted.is_empty() && page.letters.contains(&wanted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_found_in_pieces_and_in_inches() {
        let text = SheetText::new(["3.05 A 2.75", ".228-.244 TYP", ""]);
        assert_eq!(text.has_numbers(1, &Span::between(2.75, 3.05)), Some(true));
        assert_eq!(text.has_numbers(1, &Span::between(2.7, 3.05)), Some(false));
        assert_eq!(text.has_numbers(2, &Span::between(5.79, 6.2)), Some(true));
        assert_eq!(text.has_numbers(3, &Span::exact(1.0)), None);
        let wide = SheetText::new(["pitch 0 . 95 mm, height 1 .45, see 4. 95 parts"]);
        assert_eq!(wide.has_numbers(1, &Span::exact(1.45)), Some(true));
        assert_eq!(wide.has_numbers(1, &Span::exact(4.95)), Some(false));
        assert_eq!(wide.has_numbers(1, &Span::exact(0.95)), Some(true));
        assert_eq!(text.has_numbers(9, &Span::exact(1.0)), None);
    }

    #[test]
    fn pin_names_that_differ_in_a_sign_stay_apart() {
        let text = SheetText::new(["IN\u{2212} 4"]);
        assert_eq!(text.has_words(1, "IN-"), Some(true));
        assert_eq!(text.has_words(1, "IN+"), Some(false));
    }
}
