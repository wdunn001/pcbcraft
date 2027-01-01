//! Checks that set the pieces of a draft against each other and against the page text.
//!
//! # Rules
//! - Deterministic: the same draft and page text always give the same issues.
//! - A blocking issue can be cleared by changing the value, or, only for "not seen on the page",
//!   by a person confirming that one value.
//!
//! # Dependencies
//! - crates/library/src/footprint_check.rs
//! - crates/library/src/symbol_check.rs
use super::draft::{Cited, DraftFamily, PackageField as F, PartDraft, Section, Span};
use super::sheet::SheetText;
use super::{draft_footprint, draft_symbol, land, symbol, uses_maker_land};
use crate::circuit::LayoutRule;
use crate::footprint_check::FindingSeverity;
use crate::{PinKind, check_footprint, check_symbol};
use std::collections::BTreeSet;

/// Findings about house style that say nothing about the datasheet: a drafted footprint is named
/// after its part number, and its body is added later.
const STYLE_FINDINGS: [&str; 2] = ["lib_model_missing", "lib_name_not_ipc"];
/// Drawings round; two sizes closer than this agree.
const SLACK_MM: f64 = 0.05;

/// Whether an issue stops the part from being saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueLevel {
    /// The part cannot be accepted.
    Block,
    /// Worth a look; the person decides.
    Warn,
}

/// One thing wrong or doubtful in a draft.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// Stable word for tests and links.
    pub code: &'static str,
    /// Whether it stops the save.
    pub level: IssueLevel,
    /// Review page it belongs to.
    pub section: Section,
    /// Dimension it is about.
    pub field: Option<F>,
    /// Row of the pin table it is about.
    pub pin: Option<usize>,
    /// Support part of the circuit it is about, by its id.
    pub support: Option<String>,
    /// Plain sentence.
    pub message: String,
}

struct Issues(Vec<Issue>);

impl Issues {
    fn add(&mut self, code: &'static str, level: IssueLevel, section: Section, message: String) {
        self.0.push(Issue {
            code,
            level,
            section,
            field: None,
            pin: None,
            support: None,
            message,
        });
    }

    fn on_field(&mut self, code: &'static str, level: IssueLevel, field: F, message: String) {
        self.add(code, level, field.section(), message);
        if let Some(last) = self.0.last_mut() {
            last.field = Some(field);
        }
    }

    fn on_support(&mut self, code: &'static str, id: &str, message: String) {
        self.add(code, IssueLevel::Block, Section::Circuit, message);
        if let Some(last) = self.0.last_mut() {
            last.support = Some(id.to_owned());
        }
    }

    fn on_pin(&mut self, code: &'static str, level: IssueLevel, row: usize, message: String) {
        self.add(code, level, Section::Pins, message);
        if let Some(last) = self.0.last_mut() {
            last.pin = Some(row);
        }
    }

    /// Shared rule for a page: it must exist, and the value must be on it or be confirmed.
    fn page(
        &mut self,
        draft: &PartDraft,
        page: u32,
        seen: Option<bool>,
        confirmed: bool,
        what: &str,
    ) -> Option<(&'static str, IssueLevel, String)> {
        if page == 0 || page > draft.sheet.pages {
            return Some((
                "page_missing",
                IssueLevel::Block,
                format!(
                    "{what} names page {page}, the datasheet has {}.",
                    draft.sheet.pages
                ),
            ));
        }
        let text = match seen {
            Some(true) => return None,
            Some(false) => format!("{what} is not in the text of page {page}."),
            None if confirmed => return None,
            None => format!("Page {page} is a picture, so {what} could not be looked up."),
        };
        let level = if confirmed {
            IssueLevel::Warn
        } else {
            IssueLevel::Block
        };
        Some(("not_on_page", level, text))
    }
}

fn check_circuit(draft: &PartDraft, text: &SheetText, out: &mut Issues) {
    let Some(circuit) = &draft.circuit else {
        return;
    };
    if draft.circuit_left_out > 0 {
        out.add(
            "circuit_rows",
            IssueLevel::Warn,
            Section::Circuit,
            format!(
                "{} rows of the answer had no usable page or value and were left out. Compare the circuit with the drawing.",
                draft.circuit_left_out
            ),
        );
    }
    let block = |out: &mut Issues, code: &'static str, message: String| {
        out.add(code, IssueLevel::Block, Section::Circuit, message);
    };
    if let Err(why) = circuit.validate() {
        block(
            out,
            "circuit",
            format!("The circuit does not work out: {why}."),
        );
    }
    let pages = draft.sheet.pages;
    let pin = |name: &str| {
        draft
            .pins
            .iter()
            .any(|p| p.number == name || p.name.eq_ignore_ascii_case(name))
    };
    for part in &circuit.parts {
        for end in [&part.from, &part.to] {
            if !end.starts_with('#') && !pin(end) {
                block(
                    out,
                    "circuit_pin",
                    format!("{} goes to {end}, which is not a pin.", part.label),
                );
            }
        }
        if part.page > pages {
            block(
                out,
                "page_missing",
                format!(
                    "{} names page {}, the datasheet has {pages}.",
                    part.label, part.page
                ),
            );
        } else if text.has_words(part.page, &part.quote) != Some(true)
            && !draft.circuit_seen.contains(&part.id)
        {
            out.on_support(
                "not_on_page",
                &part.id,
                format!(
                    "The words for {} are not in the text of page {}.",
                    part.label.to_lowercase(),
                    part.page
                ),
            );
        }
    }
    for input in &circuit.inputs {
        let Some(page) = input.page else { continue };
        if text.has_numbers(page, &Span::exact(input.value)) != Some(true) {
            block(
                out,
                "not_on_page",
                format!(
                    "{} {} is not in the text of page {page}.",
                    input.label, input.value
                ),
            );
        }
    }
    for rule in &circuit.layout {
        let (names, page): (Vec<&String>, u32) = match rule {
            LayoutRule::Near { pin, page, .. } => (vec![pin], *page),
            LayoutRule::Kelvin { pins, page, .. } | LayoutRule::Matched { pins, page, .. } => {
                (pins.iter().collect(), *page)
            }
            LayoutRule::KeepClear { page, .. } => (vec![], *page),
        };
        if let Some(name) = names.into_iter().find(|n| !pin(n)) {
            block(
                out,
                "circuit_pin",
                format!("A layout rule names {name}, which is not a pin."),
            );
        }
        if page > pages {
            block(
                out,
                "page_missing",
                format!("A layout rule names page {page}, the datasheet has {pages}."),
            );
        }
    }
}

fn check_pins(draft: &PartDraft, text: &SheetText, out: &mut Issues) {
    if draft.mpn.trim().is_empty() {
        out.add(
            "no_mpn",
            IssueLevel::Block,
            Section::Pins,
            "The part number is empty.".into(),
        );
    }
    if draft.pins.len() > super::MAX_DRAFT_PINS {
        out.add(
            "too_many_pins",
            IssueLevel::Block,
            Section::Pins,
            format!("More than {} pins.", super::MAX_DRAFT_PINS),
        );
        return;
    }
    let mut seen = BTreeSet::new();
    for (row, pin) in draft.pins.iter().enumerate() {
        let number = pin.number.trim();
        if number.is_empty() || pin.name.trim().is_empty() {
            out.on_pin(
                "pin_incomplete",
                IssueLevel::Block,
                row,
                format!("Row {} lacks a number or a name.", row + 1),
            );
            continue;
        }
        if !seen.insert(number) {
            out.on_pin(
                "pin_twice",
                IssueLevel::Block,
                row,
                format!("Pin {number} is listed twice."),
            );
        }
        let Some(page) = pin.page else {
            out.on_pin(
                "no_page",
                IssueLevel::Block,
                row,
                format!("Pin {number} names no datasheet page."),
            );
            continue;
        };
        let name = pin.name.trim_start_matches('~');
        let what = format!("Pin {number} ({name})");
        if let Some((code, level, message)) = out.page(
            draft,
            page,
            text.has_words(page, name),
            pin.confirmed,
            &what,
        ) {
            out.on_pin(code, level, row, message);
        }
        let power = matches!(
            pin.kind,
            PinKind::PowerIn | PinKind::PowerOut | PinKind::Thermal
        );
        let upper = name.to_ascii_uppercase();
        let supply = ["VCC", "VDD", "3V3", "PVIN", "AVIN"]
            .iter()
            .any(|p| upper.starts_with(p));
        if (supply || symbol::is_ground(pin)) && !power {
            out.on_pin(
                "power_kind",
                IssueLevel::Warn,
                row,
                format!(
                    "{what} looks like a supply pin but is marked {}.",
                    pin.kind.as_str()
                ),
            );
        }
    }
    let Some(leads) = draft.package.pin_count.found().copied() else {
        return;
    };
    let absent: Vec<String> = (1..=leads.min(super::MAX_DRAFT_PINS as u32))
        .map(|n| n.to_string())
        .filter(|n| !seen.contains(n.as_str()))
        .collect();
    let extra = draft.pins.len() as i64 - i64::from(leads);
    let exposed = has_exposed(draft);
    if !absent.is_empty() {
        let list = absent
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        out.add(
            "pin_count",
            IssueLevel::Block,
            Section::Pins,
            format!("The package has {leads} leads; pin {list} is not in the table."),
        );
    } else if extra > i64::from(exposed) {
        out.add(
            "pin_count",
            IssueLevel::Block,
            Section::Pins,
            format!(
                "The table has {} pins, the package {}.",
                draft.pins.len(),
                leads + u32::from(exposed)
            ),
        );
    } else if exposed && extra == 0 {
        out.add(
            "no_exposed_pin",
            IssueLevel::Block,
            Section::Pins,
            "The package has an exposed pad; add a row that says what it connects to.".into(),
        );
    }
}

fn has_exposed(draft: &PartDraft) -> bool {
    let family = draft.package.family.found().copied();
    family.is_some_and(|f| F::ExposedX.applies(f))
        && [F::ExposedX, F::ExposedY, F::LandExposedX, F::LandExposedY]
            .iter()
            .any(|f| draft.size(*f).is_some())
}

/// Dimensions a family cannot be drawn without.
fn required(family: DraftFamily, maker: bool) -> Vec<F> {
    use DraftFamily as D;
    let mut need = vec![F::Pitch, F::BodyX, F::BodyY, F::Height];
    match family {
        D::Dip => need.extend([F::LeadSpanX, F::LeadWidth]),
        D::Module => need.extend([F::PadLength, F::PadWidth, F::Overhang, F::FirstPad]),
        _ if maker => {}
        _ => {
            need.extend([F::LeadLength, F::LeadWidth]);
            if F::LeadSpanX.applies(family) {
                need.push(F::LeadSpanX);
            }
            if F::LeadSpanY.applies(family) {
                need.push(F::LeadSpanY);
            }
        }
    }
    need
}

fn check_fact<T>(
    out: &mut Issues,
    draft: &PartDraft,
    fact: &Cited<T>,
    what: &str,
    seen: impl Fn(u32) -> Option<bool>,
) {
    let problem = match (fact.value.is_some(), fact.page) {
        (false, _) => Some((
            "missing",
            IssueLevel::Block,
            format!("{what} is not filled in."),
        )),
        (true, None) => Some((
            "no_page",
            IssueLevel::Block,
            format!("{what} names no datasheet page."),
        )),
        (true, Some(page)) => out.page(draft, page, seen(page), fact.confirmed, what),
    };
    if let Some((code, level, message)) = problem {
        out.add(code, level, Section::Package, message);
    }
}

fn check_sizes(draft: &PartDraft, text: &SheetText, out: &mut Issues) {
    let package = &draft.package;
    check_fact(out, draft, &package.family, "The package shape", |page| {
        if package.family.quote.is_empty() {
            Some(true)
        } else {
            text.has_words(page, &package.family.quote)
        }
    });
    check_fact(
        out,
        draft,
        &package.pin_count,
        "The number of leads",
        |page| {
            let count = f64::from(package.pin_count.value?);
            text.has_numbers(page, &Span::exact(count))
        },
    );
    let Some(family) = package.family.found().copied() else {
        return;
    };
    let need = required(family, uses_maker_land(draft));
    for field in F::PACKAGE.into_iter().chain(F::LAND) {
        if !field.applies(family) {
            continue;
        }
        let fact = draft.field(field);
        let label = field.label();
        let what = format!("The {label}");
        let given = fact.value.is_some_and(|s| s.numbers().next().is_some());
        let problem = match (given, fact.page) {
            (false, _) if need.contains(&field) => Some((
                "missing",
                IssueLevel::Block,
                format!("{what} is not filled in."),
            )),
            (false, _) => None,
            (true, None) => Some((
                "no_page",
                IssueLevel::Block,
                format!("{what} names no datasheet page."),
            )),
            (true, Some(page)) => {
                let seen = fact.value.and_then(|s| text.has_numbers(page, &s));
                out.page(draft, page, seen, fact.confirmed, &what)
            }
        };
        if let Some((code, level, message)) = problem {
            out.on_field(code, level, field, message);
        }
        if let Some(span) = fact.value {
            let n: Vec<f64> = span.numbers().collect();
            let zero_ok = field == F::Overhang;
            if n.iter()
                .any(|v| !v.is_finite() || *v < 0.0 || (*v == 0.0 && !zero_ok) || *v > 200.0)
            {
                out.on_field(
                    "bad_size",
                    IssueLevel::Block,
                    field,
                    format!("{what} must be between 0 and 200 mm."),
                );
            } else if n.windows(2).any(|w| w[0] > w[1]) {
                out.on_field(
                    "limits_crossed",
                    IssueLevel::Block,
                    field,
                    format!("{what} has a smallest size above its largest."),
                );
            }
        }
    }
}

/// Sizes that contradict each other.
fn check_fit(draft: &PartDraft, family: DraftFamily, out: &mut Issues) {
    use DraftFamily as D;
    if let (Ok(slots), Some(pitch)) = (land::pad_slots(draft), draft.size(F::Pitch)) {
        for (sides, field) in [([0, 2], F::BodyY), ([1, 3], F::BodyX)] {
            let steps = slots.iter().filter(|s| sides.contains(&s.side));
            let (low, high) = steps.fold((0.0_f64, 0.0_f64), |(low, high), s| {
                (low.min(s.steps), high.max(s.steps))
            });
            let row = (high - low) * pitch;
            let body = draft.field(field).found().and_then(Span::most);
            if let Some(body) = body.filter(|b| row > b + SLACK_MM) {
                out.on_field(
                    "pitch_too_long",
                    IssueLevel::Block,
                    F::Pitch,
                    format!(
                        "A row of leads at {pitch} mm is {row:.2} mm long, the {} is {body:.2} mm.",
                        field.label()
                    ),
                );
            }
        }
        let wide = draft.field(F::LeadWidth).found().and_then(Span::most);
        if let Some(wide) = wide.filter(|w| *w >= pitch && F::LeadWidth.applies(family)) {
            out.on_field(
                "leads_touch",
                IssueLevel::Block,
                F::LeadWidth,
                format!("Leads {wide} mm wide touch at a pitch of {pitch} mm."),
            );
        }
    }
    for (span, body) in [(F::LeadSpanX, F::BodyX), (F::LeadSpanY, F::BodyY)] {
        // A through-hole row may stand inside a wide body.
        if !span.applies(family) || family == D::Dip {
            continue;
        }
        if let (Some(s), Some(b)) = (draft.size(span), draft.size(body))
            && s + SLACK_MM < b
        {
            out.on_field(
                "span_inside_body",
                IssueLevel::Block,
                span,
                format!(
                    "The {} ({s:.2} mm) is less than the {} ({b:.2} mm).",
                    span.label(),
                    body.label()
                ),
            );
        }
    }
    for (pad, body) in [
        (F::ExposedX, F::BodyX),
        (F::ExposedY, F::BodyY),
        (F::LandExposedX, F::BodyX),
        (F::LandExposedY, F::BodyY),
    ] {
        if !pad.applies(family) {
            continue;
        }
        if let (Some(p), Some(b)) = (draft.size(pad), draft.size(body))
            && p >= b
        {
            out.on_field(
                "exposed_too_big",
                IssueLevel::Block,
                pad,
                format!(
                    "The {} ({p:.2} mm) does not fit under the part.",
                    pad.label()
                ),
            );
        }
    }
    if uses_maker_land(draft) && family != D::Module {
        let flat = matches!(family, D::DualFlat | D::QuadFlat);
        let tip = draft.size(if flat { F::BodyX } else { F::LeadSpanX });
        let sizes = (draft.size(F::LandSpanX), draft.size(F::PadLength));
        if let (Some(tip), (Some(span), Some(length))) = (tip, sizes) {
            let (outer, inner) = (span + length, span - length);
            if tip > outer + SLACK_MM || tip <= inner {
                out.on_field(
                    "pads_miss_leads",
                    IssueLevel::Block,
                    F::LandSpanX,
                    format!(
                        "Pads reach from {inner:.2} to {outer:.2} mm, the leads end at {tip:.2} mm."
                    ),
                );
            }
        }
        if let (Some(pad), Some(lead)) = (draft.size(F::PadWidth), draft.size(F::LeadWidth))
            && pad + SLACK_MM < lead
        {
            out.on_field(
                "pad_narrow",
                IssueLevel::Warn,
                F::PadWidth,
                format!("Pads {pad} mm wide are narrower than the {lead:.2} mm leads."),
            );
        }
    }
}

/// Everything wrong or doubtful in a draft, blocking issues first.
///
/// # Rules
/// - `text` is the datasheet's own text; without it every value has to be confirmed by hand.
pub fn check(draft: &PartDraft, text: &SheetText) -> Vec<Issue> {
    let mut out = Issues(Vec::new());
    check_pins(draft, text, &mut out);
    check_sizes(draft, text, &mut out);
    check_circuit(draft, text, &mut out);
    if let Some(family) = draft.package.family.found().copied() {
        check_fit(draft, family, &mut out);
        let incomplete = out.0.iter().any(|i| i.code == "missing");
        match draft_footprint(draft) {
            Ok(footprint) => {
                for finding in check_footprint(&footprint) {
                    // The pads of a module are off centre on purpose; its origin is the body centre.
                    let lopsided =
                        family == DraftFamily::Module && finding.code == "lib_origin_not_centre";
                    if lopsided || STYLE_FINDINGS.contains(&finding.code.as_str()) {
                        continue;
                    }
                    let level = match finding.severity {
                        FindingSeverity::Error => IssueLevel::Block,
                        FindingSeverity::Warning => IssueLevel::Warn,
                    };
                    let message = format!("{}. {}.", finding.message, finding.hint);
                    out.add("footprint", level, Section::Land, message);
                }
                let pads = footprint.pads.len();
                if pads != draft.pins.len() {
                    out.add(
                        "pads_and_pins",
                        IssueLevel::Block,
                        Section::Land,
                        format!("{pads} pads for {} pins.", draft.pins.len()),
                    );
                }
            }
            // The missing size already has its own line.
            Err(_) if incomplete => {}
            Err(reason) => out.add(
                "footprint",
                IssueLevel::Block,
                Section::Land,
                format!("No footprint: {reason}."),
            ),
        }
    }
    match draft_symbol(draft, "") {
        Ok(symbol) => {
            for finding in check_symbol(&symbol) {
                if finding.severity == FindingSeverity::Error {
                    out.add("symbol", IssueLevel::Block, Section::Pins, finding.message);
                }
            }
        }
        Err(reason) => out.add(
            "symbol",
            IssueLevel::Block,
            Section::Pins,
            format!("No symbol: {reason}."),
        ),
    }
    out.0.sort_by_key(|i| i.level == IssueLevel::Warn);
    out.0
}
