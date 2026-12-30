//! The draft record: pins, package drawing and land pattern, each value with its page.
//!
//! # Rules
//! - Lengths are millimetres. The package is seen from the top with pin 1 at the top left, so
//!   `x` runs across the two pin rows and `y` runs along them.
//! - `page` counts from 1, as the reader window shows it.
//!
//! # Dependencies
//! - crates/library/src/pin_kind.rs
use crate::PinKind;
use crate::circuit::Circuit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Most pins one draft may list.
pub const MAX_DRAFT_PINS: usize = 512;

/// One value and the datasheet page it was read from.
///
/// # Rules
/// - A value with no page is treated as not found by [`Cited::found`].
/// - `confirmed` is set only when a person has compared this one value with the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cited<T> {
    /// What was read, if anything.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
    /// Page the value was read from, counted from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// The words or numbers on the page, for the person to find.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// A person compared this value with the page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

fn none<T>() -> Option<T> {
    None
}

impl<T> Default for Cited<T> {
    fn default() -> Self {
        Self {
            value: None,
            page: None,
            quote: String::new(),
            confirmed: false,
        }
    }
}

impl<T> Cited<T> {
    /// A value read from `page`.
    pub fn new(value: T, page: u32, quote: &str) -> Self {
        Self {
            value: Some(value),
            page: Some(page),
            quote: quote.to_owned(),
            confirmed: false,
        }
    }

    /// The value, only when it names the page it came from.
    pub fn found(&self) -> Option<&T> {
        self.page.and(self.value.as_ref())
    }
}

/// A dimension as drawings give it: smallest, typical and largest, in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    /// Smallest size, when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Typical or reference size, when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nom: Option<f64>,
    /// Largest size, when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Span {
    /// One size with no tolerance.
    pub fn exact(value: f64) -> Self {
        Self {
            nom: Some(value),
            ..Self::default()
        }
    }

    /// A smallest and a largest size.
    pub fn between(min: f64, max: f64) -> Self {
        Self {
            min: Some(min),
            nom: None,
            max: Some(max),
        }
    }

    /// Every number given, smallest first.
    pub fn numbers(&self) -> impl Iterator<Item = f64> + use<> {
        [self.min, self.nom, self.max].into_iter().flatten()
    }

    /// The size as one line of text: `0.95`, `1.45 to 1.75` or `up to 1.75`.
    pub fn text(&self) -> String {
        match (self.min, self.nom, self.max) {
            (None, None, Some(max)) => format!("up to {max}"),
            (Some(min), None, None) => format!("from {min}"),
            _ => self
                .numbers()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" to "),
        }
    }

    /// Read a size as a person types it; `None` when it is no size.
    ///
    /// # Rules
    /// - One number is the typical size, two are the limits, three are smallest, typical, largest.
    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.to_lowercase();
        let numbers = lower
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
            .filter(|word| word.chars().any(|c| c.is_ascii_digit()))
            .map(|word| word.trim_matches(',').replace(',', ".").parse::<f64>().ok())
            .collect::<Option<Vec<f64>>>()?;
        match numbers.as_slice() {
            [max] if lower.trim_start().starts_with("up") || lower.contains("max") => Some(Self {
                max: Some(*max),
                ..Self::default()
            }),
            [min] if lower.trim_start().starts_with("from") || lower.contains("min") => {
                Some(Self {
                    min: Some(*min),
                    ..Self::default()
                })
            }
            [nom] => Some(Self::exact(*nom)),
            [min, max] => Some(Self::between(*min, *max)),
            [min, nom, max] => Some(Self {
                min: Some(*min),
                nom: Some(*nom),
                max: Some(*max),
            }),
            _ => None,
        }
    }

    /// The typical size: the stated one, else the middle of the limits, else the only limit.
    pub fn typical(&self) -> Option<f64> {
        match (self.nom, self.min, self.max) {
            (Some(nom), _, _) => Some(nom),
            (None, Some(min), Some(max)) => Some((min + max) / 2.0),
            (None, one, other) => one.or(other),
        }
    }

    /// The smallest size, falling back to the typical one.
    pub fn least(&self) -> Option<f64> {
        self.min.or_else(|| self.typical())
    }

    /// The largest size, falling back to the typical one.
    pub fn most(&self) -> Option<f64> {
        self.max.or_else(|| self.typical())
    }
}

/// The package shapes a draft can be drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftFamily {
    /// SOT-23 and its relatives with 3, 5, 6 or 8 leads.
    Sot,
    /// Two rows of bent leads, such as SOIC and TSSOP.
    DualLead,
    /// Four sides of bent leads, such as LQFP.
    QuadLead,
    /// Two rows of flat terminals, such as DFN and SON.
    DualFlat,
    /// Four sides of flat terminals, such as QFN.
    QuadFlat,
    /// Two rows of through-hole pins.
    Dip,
    /// A small board soldered by pads along its edges, such as a radio module.
    Module,
}

impl DraftFamily {
    /// Every family, in the order a list offers them.
    pub const ALL: [DraftFamily; 7] = [
        Self::Sot,
        Self::DualLead,
        Self::QuadLead,
        Self::DualFlat,
        Self::QuadFlat,
        Self::Dip,
        Self::Module,
    ];

    /// The word used in files and footprint names.
    pub fn id(self) -> &'static str {
        match self {
            Self::Sot => "sot",
            Self::DualLead => "dual_lead",
            Self::QuadLead => "quad_lead",
            Self::DualFlat => "dual_flat",
            Self::QuadFlat => "quad_flat",
            Self::Dip => "dip",
            Self::Module => "module",
        }
    }
}

/// One row of the pin table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftPin {
    /// Pin number as printed; the exposed pad has one too.
    pub number: String,
    /// Pin name as printed; a bar over a name is written as a leading `~`.
    pub name: String,
    /// What the pin does electrically.
    pub kind: PinKind,
    /// Which part of a multi-part symbol the pin belongs to, counted from 1.
    #[serde(default = "one")]
    pub unit: u32,
    /// Page the row was read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// A person compared this row with the page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

fn one() -> u32 {
    1
}

/// The package drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DraftPackage {
    /// The maker's name for the package, such as `SOT-23-5 (DBV)`.
    pub label: String,
    /// Shape of the package.
    pub family: Cited<DraftFamily>,
    /// Leads or terminals, without the exposed pad.
    pub pin_count: Cited<u32>,
    /// Terminals on the left, bottom, right and top side; needed for a module.
    pub sides: Cited<[u32; 4]>,
    /// Distance between neighbouring leads.
    pub pitch: Cited<Span>,
    /// Body size across the pin rows.
    pub body_x: Cited<Span>,
    /// Body size along the pin rows.
    pub body_y: Cited<Span>,
    /// Height above the board.
    pub height: Cited<Span>,
    /// Lead tip to lead tip across the rows.
    pub lead_span_x: Cited<Span>,
    /// Lead tip to lead tip along the rows, for four sided packages with leads.
    pub lead_span_y: Cited<Span>,
    /// Length of the part of the lead that is soldered.
    pub lead_length: Cited<Span>,
    /// Width of one lead.
    pub lead_width: Cited<Span>,
    /// Exposed pad size across the rows.
    pub exposed_x: Cited<Span>,
    /// Exposed pad size along the rows.
    pub exposed_y: Cited<Span>,
}

/// The land pattern the maker recommends. Empty when the datasheet gives none.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DraftLand {
    /// Centre to centre of the left and right pads.
    pub span_x: Cited<Span>,
    /// Centre to centre of the top and bottom pads.
    pub span_y: Cited<Span>,
    /// Pad size away from the body.
    pub pad_length: Cited<Span>,
    /// Pad size along the row.
    pub pad_width: Cited<Span>,
    /// Exposed pad copper across the rows.
    pub exposed_x: Cited<Span>,
    /// Exposed pad copper along the rows.
    pub exposed_y: Cited<Span>,
    /// Module: how far a pad reaches past the module edge.
    pub overhang: Cited<Span>,
    /// Module: top edge to the centre of pin 1.
    pub first_pad: Cited<Span>,
    /// Module: left edge to the centre of the exposed pad.
    pub exposed_left: Cited<Span>,
    /// Module: bottom edge to the centre of the exposed pad.
    pub exposed_bottom: Cited<Span>,
}

/// Where the draft was read from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SheetRef {
    /// Web address, when the sheet has one.
    pub url: String,
    /// File name or title.
    pub name: String,
    /// Digest of the file, so a later reading can tell whether the sheet changed.
    pub sha256: String,
    /// Number of pages.
    pub pages: u32,
}

/// A part as read from its datasheet, before anybody has agreed to it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PartDraft {
    /// Maker of the part.
    pub manufacturer: String,
    /// The part number being drafted, with its package suffix.
    pub mpn: String,
    /// What the part is, in words.
    pub description: String,
    /// The sheet the values come from.
    pub sheet: SheetRef,
    /// Model that read the sheet; empty when a person typed the values.
    pub reader: String,
    /// The pin table.
    pub pins: Vec<DraftPin>,
    /// The package drawing.
    pub package: DraftPackage,
    /// The recommended land pattern.
    pub land: DraftLand,
    /// The support parts and layout rules of the application circuit, when it has been read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub circuit: Option<Circuit>,
    /// Ids of support parts a person found on their page when the text did not hold the words.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub circuit_seen: BTreeSet<String>,
    /// Rows of the circuit answer that could not be used, so the person knows to look.
    #[serde(skip_serializing_if = "is_zero")]
    pub circuit_left_out: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A page of the review, ticked by a person when it matches the datasheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// Pin numbers, names and kinds.
    Pins,
    /// Package drawing.
    Package,
    /// Land pattern.
    Land,
    /// Support parts and layout rules.
    Circuit,
}

impl Section {
    /// Every section, in review order.
    pub const ALL: [Section; 4] = [Self::Pins, Self::Package, Self::Land, Self::Circuit];
}

/// One dimension of the package drawing or the land pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageField {
    /// See [`DraftPackage::pitch`].
    Pitch,
    /// See [`DraftPackage::body_x`].
    BodyX,
    /// See [`DraftPackage::body_y`].
    BodyY,
    /// See [`DraftPackage::height`].
    Height,
    /// See [`DraftPackage::lead_span_x`].
    LeadSpanX,
    /// See [`DraftPackage::lead_span_y`].
    LeadSpanY,
    /// See [`DraftPackage::lead_length`].
    LeadLength,
    /// See [`DraftPackage::lead_width`].
    LeadWidth,
    /// See [`DraftPackage::exposed_x`].
    ExposedX,
    /// See [`DraftPackage::exposed_y`].
    ExposedY,
    /// See [`DraftLand::span_x`].
    LandSpanX,
    /// See [`DraftLand::span_y`].
    LandSpanY,
    /// See [`DraftLand::pad_length`].
    PadLength,
    /// See [`DraftLand::pad_width`].
    PadWidth,
    /// See [`DraftLand::exposed_x`].
    LandExposedX,
    /// See [`DraftLand::exposed_y`].
    LandExposedY,
    /// See [`DraftLand::overhang`].
    Overhang,
    /// See [`DraftLand::first_pad`].
    FirstPad,
    /// See [`DraftLand::exposed_left`].
    ExposedLeft,
    /// See [`DraftLand::exposed_bottom`].
    ExposedBottom,
}

impl PackageField {
    /// Dimensions of the package drawing, in review order.
    pub const PACKAGE: [PackageField; 10] = [
        Self::Pitch,
        Self::BodyX,
        Self::BodyY,
        Self::Height,
        Self::LeadSpanX,
        Self::LeadSpanY,
        Self::LeadLength,
        Self::LeadWidth,
        Self::ExposedX,
        Self::ExposedY,
    ];
    /// Dimensions of the land pattern, in review order.
    pub const LAND: [PackageField; 10] = [
        Self::LandSpanX,
        Self::LandSpanY,
        Self::PadLength,
        Self::PadWidth,
        Self::LandExposedX,
        Self::LandExposedY,
        Self::Overhang,
        Self::FirstPad,
        Self::ExposedLeft,
        Self::ExposedBottom,
    ];

    /// The review page this dimension is on.
    pub fn section(self) -> Section {
        if Self::PACKAGE.contains(&self) {
            Section::Package
        } else {
            Section::Land
        }
    }

    /// The word used in messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pitch => "pitch",
            Self::BodyX => "body width across the rows",
            Self::BodyY => "body length along the rows",
            Self::Height => "height",
            Self::LeadSpanX => "lead span across the rows",
            Self::LeadSpanY => "lead span along the rows",
            Self::LeadLength => "lead length",
            Self::LeadWidth => "lead width",
            Self::ExposedX => "exposed pad width",
            Self::ExposedY => "exposed pad length",
            Self::LandSpanX => "pad row spacing across",
            Self::LandSpanY => "pad row spacing along",
            Self::PadLength => "pad length",
            Self::PadWidth => "pad width",
            Self::LandExposedX => "exposed pad copper width",
            Self::LandExposedY => "exposed pad copper length",
            Self::Overhang => "pad reach past the edge",
            Self::FirstPad => "top edge to pin 1",
            Self::ExposedLeft => "left edge to exposed pad centre",
            Self::ExposedBottom => "bottom edge to exposed pad centre",
        }
    }

    /// Whether a package of `family` is drawn with this dimension at all.
    pub fn applies(self, family: DraftFamily) -> bool {
        use DraftFamily as F;
        match self {
            Self::Pitch
            | Self::BodyX
            | Self::BodyY
            | Self::Height
            | Self::PadLength
            | Self::PadWidth => true,
            Self::LeadWidth => family != F::Module,
            Self::LeadSpanX => matches!(family, F::Sot | F::DualLead | F::QuadLead | F::Dip),
            Self::LeadSpanY => family == F::QuadLead,
            Self::LeadLength => !matches!(family, F::Dip | F::Module),
            Self::ExposedX | Self::ExposedY | Self::LandExposedX | Self::LandExposedY => {
                !matches!(family, F::Sot | F::Dip)
            }
            Self::LandSpanX => !matches!(family, F::Dip | F::Module),
            Self::LandSpanY => matches!(family, F::QuadLead | F::QuadFlat),
            Self::Overhang | Self::FirstPad | Self::ExposedLeft | Self::ExposedBottom => {
                family == F::Module
            }
        }
    }
}

impl PartDraft {
    /// One dimension of the draft.
    pub fn field(&self, field: PackageField) -> &Cited<Span> {
        let (p, l) = (&self.package, &self.land);
        match field {
            PackageField::Pitch => &p.pitch,
            PackageField::BodyX => &p.body_x,
            PackageField::BodyY => &p.body_y,
            PackageField::Height => &p.height,
            PackageField::LeadSpanX => &p.lead_span_x,
            PackageField::LeadSpanY => &p.lead_span_y,
            PackageField::LeadLength => &p.lead_length,
            PackageField::LeadWidth => &p.lead_width,
            PackageField::ExposedX => &p.exposed_x,
            PackageField::ExposedY => &p.exposed_y,
            PackageField::LandSpanX => &l.span_x,
            PackageField::LandSpanY => &l.span_y,
            PackageField::PadLength => &l.pad_length,
            PackageField::PadWidth => &l.pad_width,
            PackageField::LandExposedX => &l.exposed_x,
            PackageField::LandExposedY => &l.exposed_y,
            PackageField::Overhang => &l.overhang,
            PackageField::FirstPad => &l.first_pad,
            PackageField::ExposedLeft => &l.exposed_left,
            PackageField::ExposedBottom => &l.exposed_bottom,
        }
    }

    /// One dimension of the draft, to change it.
    pub fn field_mut(&mut self, field: PackageField) -> &mut Cited<Span> {
        let (p, l) = (&mut self.package, &mut self.land);
        match field {
            PackageField::Pitch => &mut p.pitch,
            PackageField::BodyX => &mut p.body_x,
            PackageField::BodyY => &mut p.body_y,
            PackageField::Height => &mut p.height,
            PackageField::LeadSpanX => &mut p.lead_span_x,
            PackageField::LeadSpanY => &mut p.lead_span_y,
            PackageField::LeadLength => &mut p.lead_length,
            PackageField::LeadWidth => &mut p.lead_width,
            PackageField::ExposedX => &mut p.exposed_x,
            PackageField::ExposedY => &mut p.exposed_y,
            PackageField::LandSpanX => &mut l.span_x,
            PackageField::LandSpanY => &mut l.span_y,
            PackageField::PadLength => &mut l.pad_length,
            PackageField::PadWidth => &mut l.pad_width,
            PackageField::LandExposedX => &mut l.exposed_x,
            PackageField::LandExposedY => &mut l.exposed_y,
            PackageField::Overhang => &mut l.overhang,
            PackageField::FirstPad => &mut l.first_pad,
            PackageField::ExposedLeft => &mut l.exposed_left,
            PackageField::ExposedBottom => &mut l.exposed_bottom,
        }
    }

    /// The typical size of a dimension that names its page.
    pub fn size(&self, field: PackageField) -> Option<f64> {
        self.field(field).found().and_then(Span::typical)
    }

    /// The row for the exposed pad: the one numbered past the leads, or not numbered at all.
    pub fn exposed_pin(&self) -> Option<&DraftPin> {
        let leads = *self.package.pin_count.found()?;
        self.pins
            .iter()
            .find(|p| p.number.parse::<u32>().map_or(true, |n| n > leads))
    }
}
