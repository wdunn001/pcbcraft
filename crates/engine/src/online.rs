//! Online library import commands. The caller fetches files from the network;
//! the engine only processes the parsed definitions it receives.
//!
//! # Rules
//! - Both commands run inside one `Session::batch` step; one undo reverts all.
//! - A name held by different content is refused unless `on_conflict` allows it.
//! - A stored symbol whose footprint link works is never linked to a footprint of another
//!   name unless `on_conflict` allows it.
//! - A pad and pin number mismatch fails the whole command and changes nothing.
//!
//! # Dependencies
//! - crates/engine/src/authoring.rs
//! - crates/engine/src/lib.rs
//! - crates/library/src/online_import.rs
use super::authoring::{self, ModelParams};
use super::*;
use pcbcraft_library::cad::Provenance;
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};

const MAX_NOTICES: usize = 4;
const MAX_NOTICE_BYTES: usize = 1024;
const MAX_FIELDS: usize = 8;
const MAX_COORDINATE: f64 = 100_000.0;

pub(super) fn commands() -> Vec<CommandSpec> {
    let import_props = json!({
        "symbol":{"type":"object","description":"a symbol definition as the library readers emit it"},
        "footprint":{"type":"object","description":"an optional footprint definition as the library readers emit it"},
        "model":{"type":"object","description":"an optional 3D model reference for the footprint: path with optional offset, scale and rotate, and an optional SolidCraft part name when the file holds more than one component",
            "properties":{"path":{"type":"string","maxLength":1024},
                "offset":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "scale":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "rotate":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                "cad_part":{"type":"string","maxLength":128}},
            "required":["path"],"additionalProperties":false},
        "notices":{"type":"array","maxItems":MAX_NOTICES,"items":{"type":"string","maxLength":MAX_NOTICE_BYTES},"description":"source and licence notices to record with the part"},
        "on_conflict":{"type":"string","enum":["refuse","replace","keep_both"],"default":"refuse","description":"what to do when a different part already holds the same name"}
    });
    let mut place_props = import_props.clone();
    if let Some(map) = place_props.as_object_mut() {
        map.insert("target".into(), json!({"type":"string","enum":["schematic","layout"],"description":"the view the part was dropped on"}));
        map.insert("position".into(), point_schema());
        map.insert("schematic_position".into(), point_schema());
        map.insert("sheet".into(), json!({"type":"integer","minimum":0,"description":"the schematic page the part goes on; Main when left out"}));
        map.insert("reference".into(), json!({"type":"string","maxLength":64}));
        map.insert("value".into(), json!({"type":"string","maxLength":256}));
        map.insert(
            "rotation".into(),
            json!({"type":"number","description":"starting rotation in degrees"}),
        );
        map.insert("sourcing".into(), json!({"type":"object","description":"typed sourcing record for the placed part: manufacturer, mpn, description, suppliers, datasheet_url, lifecycle, stock, retrieved_at"}));
        map.insert("fields".into(), json!({"type":"array","maxItems":MAX_FIELDS,"items":{"type":"object","properties":{"key":{"type":"string","maxLength":64},"value":{"type":"string","maxLength":256}},"required":["key","value"],"additionalProperties":false}}));
    }
    vec![
        CommandSpec {
            id: "library.import_online",
            description: "Add a part fetched from an online library to the project library as one undoable step: its symbol, an optional footprint and 3D model reference, and the source and licence notices; a part already there with identical content changes nothing, and a different part with the same name is refused unless replace or keep_both is chosen",
            input_schema: schema(import_props, &["symbol"]),
        },
        CommandSpec {
            id: "library.place_online",
            description: "Import an online library part and place it in one undoable step: on the schematic the symbol is placed at the position; on the layout the part is also added to the schematic at a free spot and its footprint is put on the board at the position; the footprint pad numbers must match the symbol pins or nothing changes",
            input_schema: schema(place_props, &["symbol", "target", "position"]),
        },
        CommandSpec {
            id: "library.online_status",
            description: "List each project-library notice that records an online import, with its source id, upstream path and stored file revision, without using the network",
            input_schema: schema(json!({}), &[] as &[&str]),
        },
    ]
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Conflict {
    #[default]
    Refuse,
    Replace,
    KeepBoth,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelRef {
    path: String,
    #[serde(default)]
    offset: Option<[f64; 3]>,
    #[serde(default)]
    scale: Option<[f64; 3]>,
    #[serde(default)]
    rotate: Option<[f64; 3]>,
    #[serde(default)]
    cad_part: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportParams {
    symbol: SymbolDefinition,
    #[serde(default)]
    footprint: Option<FootprintDefinition>,
    #[serde(default)]
    model: Option<ModelRef>,
    #[serde(default)]
    notices: Vec<String>,
    #[serde(default)]
    on_conflict: Conflict,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Target {
    Schematic,
    Layout,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldRef {
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceParams {
    symbol: SymbolDefinition,
    #[serde(default)]
    footprint: Option<FootprintDefinition>,
    #[serde(default)]
    model: Option<ModelRef>,
    #[serde(default)]
    notices: Vec<String>,
    #[serde(default)]
    on_conflict: Conflict,
    target: Target,
    position: Point,
    #[serde(default)]
    schematic_position: Option<Point>,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    rotation: Option<f64>,
    #[serde(default)]
    fields: Vec<FieldRef>,
    #[serde(default)]
    sourcing: Option<pcbcraft_doc::Sourcing>,
    /// Part record that belongs to the symbol and footprint.
    #[serde(default)]
    part: Option<pcbcraft_library::Part>,
    /// The schematic page the part goes on; Main when absent.
    #[serde(default)]
    sheet: Option<Id>,
}

/// What an import did, for the command's answer.
struct Imported {
    symbol: SymbolDefinition,
    footprint: Option<FootprintDefinition>,
    unchanged: bool,
}

pub(super) fn run(
    p: &mut Project,
    next: &mut Id,
    command: &str,
    params: &Value,
) -> Option<Result<Value, Error>> {
    match command {
        "library.import_online" => Some(import_command(p, params)),
        "library.place_online" => Some(place_command(p, next, params)),
        "library.online_status" => Some(Ok(online_status(p))),
        _ => None,
    }
}

fn online_status(p: &Project) -> Value {
    let entries: Vec<Value> = p
        .library
        .notices
        .iter()
        .filter_map(|notice| {
            Provenance::parse_notice(notice).ok().map(|parsed| {
                json!({
                    "notice": notice,
                    "kind": parsed.kind,
                    "source_id": parsed.source_id,
                    "upstream_path": parsed.upstream_path,
                    "blob_id": parsed.blob_id,
                    "commit_id": parsed.commit_id,
                })
            })
        })
        .collect();
    json!({ "entries": entries })
}

fn import_command(p: &mut Project, params: &Value) -> Result<Value, Error> {
    let a: ImportParams = parse(params)?;
    let done = import(p, a.symbol, a.footprint, a.model, &a.notices, a.on_conflict)?;
    Ok(json!({
        "symbol": done.symbol.name,
        "footprint": done.footprint.as_ref().map(|f| f.name.clone()),
        "unchanged": done.unchanged,
    }))
}

fn place_command(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    let a: PlaceParams = parse(params)?;
    let in_range = |pt: &Point| {
        pt.x.is_finite()
            && pt.y.is_finite()
            && pt.x.abs() <= MAX_COORDINATE
            && pt.y.abs() <= MAX_COORDINATE
    };
    if !in_range(&a.position) || a.schematic_position.as_ref().is_some_and(|s| !in_range(s)) {
        return Err(Error::Invalid(
            "the position must be finite and within 100000 mm".into(),
        ));
    }
    if a.fields.len() > MAX_FIELDS {
        return Err(Error::Invalid(format!(
            "at most {MAX_FIELDS} fields can come with a part"
        )));
    }
    if let Some(r) = &a.reference
        && (r.is_empty()
            || r.len() > 64
            || r.chars().any(char::is_control)
            || p.components.iter().any(|c| c.reference == *r))
    {
        return Err(Error::Invalid(format!(
            "reference {r} is empty, too long or already in use"
        )));
    }
    super::check_sheet(p, a.sheet)?;
    if let Some(sourcing) = &a.sourcing {
        sourcing.validate().map_err(Error::Invalid)?;
    }
    if a.target == Target::Layout && a.footprint.is_none() {
        return Err(Error::Invalid(
            "a part needs a footprint to be placed on the layout".into(),
        ));
    }
    let done = import(p, a.symbol, a.footprint, a.model, &a.notices, a.on_conflict)?;
    let at = match (a.target, a.schematic_position) {
        (Target::Schematic, _) => a.position,
        (Target::Layout, Some(s)) => s,
        (Target::Layout, None) => free_schematic_spot(p),
    };
    let placed = place_definition(
        p,
        next,
        "project".into(),
        done.symbol.clone(),
        at,
        a.reference,
        a.value,
    )?;
    let placed = turn_placed(&placed, p, a.rotation)?;
    super::put_on_sheet(&placed, p, a.sheet)?;
    let id = placed["id"].as_u64().ok_or_else(missing)?;
    for f in &a.fields {
        let component = p
            .components
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(missing)?;
        set_component_field(component, &f.key, Some(&f.value))?;
    }
    if let Some(sourcing) = a.sourcing {
        p.components
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(missing)?
            .sourcing = sourcing;
    }
    if let Some(part) = a.part {
        let kept = keep_part(p, next, part, &done)?;
        p.components
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(missing)?
            .part = Some(kept);
    }
    if let Some(fp) = &done.footprint {
        assign_definition(p, id, "project".into(), fp.clone())?;
    }
    let footprint_id = if a.target == Target::Layout {
        let fid = allocate(next)?;
        let component = p
            .components
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(missing)?;
        let pads = component_pads(component);
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: fid,
            component: id,
            position: a.position,
            rotation: 0.0,
            locked: None,
            side: None,
            pads,
        });
        Some(fid)
    } else {
        None
    };
    let reference = p
        .components
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.reference.clone())
        .unwrap_or_default();
    Ok(json!({
        "component": id,
        "reference": reference,
        "footprint": footprint_id,
        "symbol": done.symbol.name,
        "footprint_name": done.footprint.as_ref().map(|f| f.name.clone()),
        "footprint_missing": done.footprint.is_none(),
        "unchanged": done.unchanged,
    }))
}

/// Keep the part record that came with a placed part and answer its id.
///
/// # Rules
/// - One record per manufacturer and part number; its id stays, so other placed parts keep it.
/// - The names follow the import, which may have renamed the definitions.
fn keep_part(
    p: &mut Project,
    next: &mut Id,
    mut part: pcbcraft_library::Part,
    done: &Imported,
) -> Result<Id, Error> {
    part.symbol = done.symbol.name.clone();
    if let Some(footprint) = &done.footprint {
        part.footprint = footprint.name.clone();
    }
    part.verification = Default::default();
    let held =
        p.library.parts.iter().position(|x| {
            x.mpn == part.mpn && x.manufacturer.eq_ignore_ascii_case(&part.manufacturer)
        });
    part.id = match held.and_then(|i| p.library.parts.get(i)) {
        Some(old) => old.id,
        None => allocate(next)?,
    };
    let id = part.id;
    part.validate().map_err(|e| Error::Invalid(e.to_string()))?;
    match held.and_then(|i| p.library.parts.get_mut(i)) {
        Some(old) => *old = part,
        None => p.library.parts.push(part),
    }
    p.library.parts.sort_by(|a, b| a.mpn.cmp(&b.mpn));
    p.library.validate()?;
    Ok(id)
}

/// Add the definitions and notices to the project library.
fn import(
    p: &mut Project,
    mut symbol: SymbolDefinition,
    mut footprint: Option<FootprintDefinition>,
    model: Option<ModelRef>,
    notices: &[String],
    on_conflict: Conflict,
) -> Result<Imported, Error> {
    if notices.len() > MAX_NOTICES
        || notices
            .iter()
            .any(|n| n.is_empty() || n.len() > MAX_NOTICE_BYTES || n.chars().any(char::is_control))
    {
        return Err(Error::Invalid(format!(
            "at most {MAX_NOTICES} notices of 1 to {MAX_NOTICE_BYTES} bytes without control characters"
        )));
    }
    symbol
        .validate()
        .map_err(|e| Error::Invalid(e.to_string()))?;
    if model.is_some() && footprint.is_none() {
        return Err(Error::Invalid(
            "a 3D model needs a footprint to attach to".into(),
        ));
    }
    if let (Some(fp), Some(m)) = (footprint.as_mut(), model) {
        let built = authoring::build_model(&ModelParams {
            name: fp.name.clone(),
            path: m.path,
            offset: m.offset,
            scale: m.scale,
            rotate: m.rotate,
            cad_part: m.cad_part,
            body_id: Default::default(),
        })?;
        fp.model = Some(built);
    }
    if let Some(fp) = &footprint {
        fp.validate().map_err(|e| Error::Invalid(e.to_string()))?;
    }

    let mut write_footprint = false;
    let mut footprint_renamed = false;
    if let Some(fp) = footprint.as_mut() {
        match p.library.footprints.iter().find(|f| f.name == fp.name) {
            None => write_footprint = true,
            Some(e) if *e == *fp => {}
            Some(_) => match on_conflict {
                Conflict::Refuse => return Err(refusal("footprint", &fp.name)),
                Conflict::Replace => write_footprint = true,
                Conflict::KeepBoth => {
                    fp.name = free_name(&fp.name, |n| {
                        p.library.footprints.iter().any(|f| f.name == n)
                    })?;
                    write_footprint = true;
                    footprint_renamed = true;
                }
            },
        }
    }
    let as_sent = symbol.clone();
    if let Some(fp) = &footprint {
        symbol.footprint = fp.name.clone();
    }
    let mut write_symbol = false;
    match p.library.symbols.iter().find(|s| s.name == symbol.name) {
        None => write_symbol = true,
        Some(e) if symbols_same_for_import(e, &symbol) => {}
        // Only the link differs, and it leads nowhere or its footprint was just stored anew.
        Some(e)
            if symbols_same_modulo_footprint_link(e, &symbol)
                && (footprint_renamed || !footprint_link_held(p, e)) =>
        {
            write_symbol = true;
        }
        // The symbol is the stored one, sent with another footprint: its own link stays.
        Some(e) if on_conflict != Conflict::Replace && symbols_same_for_import(e, &as_sent) => {
            symbol = e.clone();
        }
        Some(_) => match on_conflict {
            Conflict::Refuse => return Err(refusal("symbol", &symbol.name)),
            Conflict::Replace => write_symbol = true,
            Conflict::KeepBoth => {
                symbol.name = free_name(&symbol.name, |n| {
                    p.library.symbols.iter().any(|s| s.name == n)
                })?;
                write_symbol = true;
            }
        },
    }
    if write_symbol {
        upsert_symbol(p, symbol.clone());
    }
    if write_footprint && let Some(fp) = &footprint {
        upsert_footprint(p, fp.clone());
    }
    let mut notice_added = false;
    for n in notices {
        // A replaced copy keeps one notice per upstream file: the one for what it now holds.
        if on_conflict == Conflict::Replace {
            let held = p.library.notices.len();
            p.library
                .notices
                .retain(|old| old == n || !same_upstream_file(old, n));
            notice_added |= p.library.notices.len() != held;
        }
        if !p.library.notices.contains(n) {
            p.library.notices.push(n.clone());
            notice_added = true;
        }
    }
    let unchanged = !(write_symbol || write_footprint || notice_added);
    p.library.validate()?;
    Ok(Imported {
        symbol,
        footprint,
        unchanged,
    })
}

/// True when two notices record the same upstream file, at whatever revision.
fn same_upstream_file(a: &str, b: &str) -> bool {
    match (Provenance::parse_notice(a), Provenance::parse_notice(b)) {
        (Ok(a), Ok(b)) => {
            a.kind == b.kind
                && a.source_id == b.source_id
                && a.source_name == b.source_name
                && a.upstream_path == b.upstream_path
        }
        _ => false,
    }
}

fn refusal(what: &str, name: &str) -> Error {
    Error::ImportNameConflict {
        what: what.to_owned(),
        name: name.to_owned(),
    }
}

/// True when two symbols match for import, including when only the linked
/// footprint field differs by a library prefix.
fn symbols_same_for_import(stored: &SymbolDefinition, incoming: &SymbolDefinition) -> bool {
    if stored == incoming {
        return true;
    }
    let mut a = stored.clone();
    let mut b = incoming.clone();
    a.footprint = bare_footprint_field_name(&a.footprint).to_owned();
    b.footprint = bare_footprint_field_name(&b.footprint).to_owned();
    a == b
}

fn bare_footprint_field_name(field: &str) -> &str {
    let trimmed = field.trim();
    trimmed
        .split_once(':')
        .map(|(_, name)| name.trim())
        .unwrap_or(trimmed)
}

/// True when the footprint a stored symbol links to is in the project library.
fn footprint_link_held(p: &Project, stored: &SymbolDefinition) -> bool {
    let name = bare_footprint_field_name(&stored.footprint);
    p.library.footprints.iter().any(|f| f.name == name)
}

/// True when every field but the linked footprint name matches.
fn symbols_same_modulo_footprint_link(
    stored: &SymbolDefinition,
    incoming: &SymbolDefinition,
) -> bool {
    let mut a = stored.clone();
    let mut b = incoming.clone();
    a.footprint.clear();
    b.footprint.clear();
    a == b
}

/// First `name_2`, `name_3`, ... that is not taken.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Result<String, Error> {
    for n in 2..=99 {
        let candidate = format!("{name}_{n}");
        if !taken(&candidate) {
            return Ok(candidate);
        }
    }
    Err(Error::Invalid(format!(
        "no free name found for {name} in the project library"
    )))
}

fn upsert_symbol(p: &mut Project, def: SymbolDefinition) {
    if let Some(existing) = p.library.symbols.iter_mut().find(|s| s.name == def.name) {
        *existing = def;
    } else {
        p.library.symbols.push(def);
    }
    p.library.symbols.sort_by(|a, b| a.name.cmp(&b.name));
}

fn upsert_footprint(p: &mut Project, def: FootprintDefinition) {
    if let Some(existing) = p.library.footprints.iter_mut().find(|f| f.name == def.name) {
        *existing = def;
    } else {
        p.library.footprints.push(def);
    }
    p.library.footprints.sort_by(|a, b| a.name.cmp(&b.name));
}

/// The next free grid cell on the root sheet, so a part that arrives from the
/// layout lands beside the others without wires.
fn free_schematic_spot(p: &Project) -> Point {
    for k in 0..4096u32 {
        let candidate = Point::new(
            30.0 + f64::from(k % 6) * 40.0,
            30.0 + f64::from(k / 6) * 30.0,
        );
        let taken = p.components.iter().any(|c| {
            c.sheet == 0
                && (c.position.x - candidate.x).abs() < 30.0
                && (c.position.y - candidate.y).abs() < 22.0
        });
        if !taken {
            return candidate;
        }
    }
    Point::new(30.0, 30.0)
}

#[cfg(test)]
mod tests;
