//! Bounded STEP exchange parsing and merging for board export. Reads vendor
//! bodies as text, renumbers entity ids, keeps each body's unit context, and
//! writes assembly occurrences. Pure Rust; no file I/O here.

use crate::apply_matrix;
use std::collections::BTreeMap;

/// Largest vendor STEP body accepted for merge, in bytes.
pub const MAX_EXCHANGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_EXCHANGE_ENTITIES: usize = 50_000;
const MAX_EXCHANGE_LINES: usize = 400_000;

/// One parsed DATA section: entity id and the text after `#id =`, without the
/// trailing semicolon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exchange {
    pub entities: Vec<(u32, String)>,
}

/// Links created when a vendor body is appended to a board document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VendorLinks {
    pub product: u32,
    pub product_definition: u32,
    pub product_definition_shape: u32,
    pub shape_representation: u32,
}

/// Board assembly anchors used when placing a vendor body on the export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardAssemblyContext {
    pub product_definition: u32,
    pub shape_representation: u32,
    pub axis: u32,
    pub reference: u32,
}

/// Parse the DATA section of an AP214 exchange file.
pub fn parse_exchange(text: &str) -> Result<Exchange, String> {
    if text.len() > MAX_EXCHANGE_BYTES {
        return Err("the model file is over the size limit for a board export".into());
    }
    let upper = text.to_ascii_uppercase();
    let data_start = upper
        .find("DATA;")
        .ok_or("the model file has no STEP data section")?;
    let data = &text[data_start + 5..];
    let end = find_endsec_token(data).unwrap_or(data.len());
    let data = &data[..end];
    let mut entities = Vec::new();
    for record in split_data_records(data)? {
        let record = strip_block_comments_outside_strings(&record);
        let Some(rest) = entity_record_text(&record) else {
            continue;
        };
        let Some(id_and_body) = rest.strip_prefix('#') else {
            continue;
        };
        let (id_text, body) = id_and_body
            .split_once('=')
            .ok_or("the model file has a damaged entity record")?;
        let id: u32 = id_text
            .trim()
            .parse()
            .map_err(|_| "the model file has a damaged entity id")?;
        if id == 0 {
            return Err("the model file has a damaged entity id".into());
        }
        let body = body.trim().trim_end_matches(';').trim();
        if body.is_empty() {
            return Err("the model file has an empty entity record".into());
        }
        entities.push((id, body.to_string()));
        if entities.len() > MAX_EXCHANGE_ENTITIES {
            return Err("the model file has too many entities for a board export".into());
        }
    }
    if entities.is_empty() {
        return Err("the model file holds no entities".into());
    }
    entities.sort_by_key(|(id, _)| *id);
    Ok(Exchange { entities })
}

/// Split the DATA section body into semicolon-terminated records. Line breaks
/// inside a record are layout only and are not kept in the output.
fn split_data_records(data: &str) -> Result<Vec<String>, String> {
    let bytes = data.as_bytes();
    let mut records = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    let mut lines = 0usize;
    let mut in_string = false;
    let mut in_comment = false;

    while index < bytes.len() {
        let byte = bytes[index];
        if in_comment {
            if byte == b'*' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
                in_comment = false;
                index += 2;
                continue;
            }
            if byte == b'\n' {
                lines += 1;
                if lines > MAX_EXCHANGE_LINES {
                    return Err("the model file has too many lines for a board export".into());
                }
            }
            index += 1;
            continue;
        }
        if in_string {
            if byte == b'\n' {
                lines += 1;
                if lines > MAX_EXCHANGE_LINES {
                    return Err("the model file has too many lines for a board export".into());
                }
            }
            if byte == b'\'' {
                if index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                    index += 2;
                    continue;
                }
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'\n' {
            lines += 1;
            if lines > MAX_EXCHANGE_LINES {
                return Err("the model file has too many lines for a board export".into());
            }
            index += 1;
            continue;
        }
        if byte == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            in_comment = true;
            index += 2;
            continue;
        }
        if byte == b'\'' {
            in_string = true;
            index += 1;
            continue;
        }
        if byte == b';' {
            records.push(data_record_without_layout_breaks(&data[start..index]));
            index += 1;
            start = index;
            continue;
        }
        index += 1;
    }
    if start < bytes.len() {
        let tail = strip_block_comments_outside_strings(&data_record_without_layout_breaks(
            &data[start..],
        ));
        if !tail.trim().is_empty() {
            return Err("the model file has a damaged entity record".into());
        }
    }
    Ok(records)
}

/// Start index of an `ENDSEC;` token outside strings and block comments, if any.
fn find_endsec_token(data: &str) -> Option<usize> {
    let bytes = data.as_bytes();
    let mut index = 0usize;
    let mut in_string = false;
    let mut in_comment = false;
    const MARKER: &[u8] = b"ENDSEC";
    while index < bytes.len() {
        let byte = bytes[index];
        if in_comment {
            if byte == b'*' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
                in_comment = false;
                index += 2;
                continue;
            }
            index += 1;
            continue;
        }
        if in_string {
            if byte == b'\'' {
                if index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                    index += 2;
                    continue;
                }
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            in_comment = true;
            index += 2;
            continue;
        }
        if byte == b'\'' {
            in_string = true;
            index += 1;
            continue;
        }
        if bytes_eq_ascii_ci(bytes, index, MARKER) {
            let tail = skip_step_whitespace_and_block_comments(bytes, index + MARKER.len());
            if tail < bytes.len() && bytes[tail] == b';' {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn bytes_eq_ascii_ci(bytes: &[u8], index: usize, word: &[u8]) -> bool {
    if index + word.len() > bytes.len() {
        return false;
    }
    bytes[index..index + word.len()]
        .iter()
        .zip(word.iter())
        .all(|(left, right)| left.eq_ignore_ascii_case(right))
}

/// Removes `/* */` segments outside quoted strings in one DATA record.
///
/// Each removed segment becomes one ASCII space so tokens on either side stay separate.
fn strip_block_comments_outside_strings(record: &str) -> String {
    let bytes = record.as_bytes();
    let mut out = Vec::with_capacity(record.len());
    let mut index = 0usize;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            out.push(byte);
            if byte == b'\'' {
                if index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                    out.push(b'\'');
                    index += 2;
                    continue;
                }
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            index += 2;
            while index < bytes.len() {
                if bytes[index] == b'*' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
                    index += 2;
                    out.push(b' ');
                    break;
                }
                index += 1;
            }
            continue;
        }
        if byte == b'\'' {
            in_string = true;
            out.push(b'\'');
            index += 1;
            continue;
        }
        out.push(byte);
        index += 1;
    }
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(_) => record.to_string(),
    }
}

fn data_record_without_layout_breaks(record: &str) -> String {
    let mut out = String::with_capacity(record.len());
    for ch in record.chars() {
        if ch != '\n' && ch != '\r' {
            out.push(ch);
        }
    }
    out
}

/// Leading whitespace and block comments before the `#id` of one DATA record.
fn entity_record_text(record: &str) -> Option<&str> {
    let mut rest = record.trim();
    loop {
        if rest.is_empty() {
            return None;
        }
        if let Some(tail) = rest.strip_prefix("/*") {
            let end = tail.find("*/")?;
            rest = tail[end + 2..].trim_start();
            continue;
        }
        if rest.starts_with('#') {
            return Some(rest);
        }
        return None;
    }
}

/// Map vendor entity ids to consecutive ids starting at `start`, rewriting
/// in-body references so [`StepWriter::push_entity`] can append them.
pub fn compact_renumber(exchange: Exchange, start: u32) -> Exchange {
    if exchange.entities.is_empty() {
        return exchange;
    }
    let mut map = BTreeMap::new();
    let mut next = start;
    for (id, _) in &exchange.entities {
        if map.contains_key(id) {
            continue;
        }
        map.insert(*id, next);
        next += 1;
    }
    Exchange {
        entities: exchange
            .entities
            .into_iter()
            .map(|(id, body)| (map[&id], rewrite_refs(&body, &map)))
            .collect(),
    }
}

fn rewrite_refs(body: &str, map: &BTreeMap<u32, u32>) -> String {
    let bytes = body.as_bytes();
    let mut out = String::with_capacity(body.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'#' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > index + 1 {
                let id: u32 = body[index + 1..end].parse().unwrap_or(0);
                if let Some(new_id) = map.get(&id) {
                    out.push('#');
                    out.push_str(&new_id.to_string());
                    index = end;
                    continue;
                }
            }
        }
        let Some(ch) = body[index..].chars().next() else {
            index += 1;
            continue;
        };
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

/// Scale factor from the body's length unit to millimetres.
pub fn unit_scale_to_mm(exchange: &Exchange) -> f64 {
    let joined = exchange
        .entities
        .iter()
        .map(|(_, b)| b.as_str())
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_uppercase();
    if joined.contains(".INCH.") || joined.contains(".IN.") {
        return 25.4;
    }
    1.0
}

/// Multiply every cartesian point coordinate by `scale`.
pub fn scale_cartesian_points(exchange: &mut Exchange, scale: f64) {
    if (scale - 1.0).abs() < 1e-12 {
        return;
    }
    for (_, body) in &mut exchange.entities {
        *body = scale_points_in_body(body, scale);
    }
}

fn scale_points_in_body(body: &str, scale: f64) -> String {
    let marker = "CARTESIAN_POINT(";
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find(marker) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(open) = tail.find('(') else {
            out.push_str(tail);
            return out;
        };
        let Some(close) = find_matching_paren(tail, open) else {
            out.push_str(tail);
            return out;
        };
        let inside = &tail[open + 1..close];
        let scaled = scale_point_tuple(inside, scale);
        out.push_str(marker);
        out.push('(');
        out.push_str(&scaled);
        out.push(')');
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    out
}

fn find_matching_paren(text: &str, open_index: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (i, ch) in text[open_index..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open_index + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn scale_point_tuple(inside: &str, scale: f64) -> String {
    let Some(comma) = inside.find(',') else {
        return inside.to_string();
    };
    let name = &inside[..comma];
    let coords = inside[comma + 1..].trim();
    let Some(open) = coords.find('(') else {
        return inside.to_string();
    };
    let Some(close) = coords.rfind(')') else {
        return inside.to_string();
    };
    let triple = &coords[open + 1..close];
    let parts: Vec<&str> = triple.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return inside.to_string();
    }
    let scaled: Vec<String> = parts
        .iter()
        .map(|p| {
            p.parse::<f64>()
                .map(|v| format!("{:.4}", v * scale))
                .unwrap_or_else(|_| (*p).to_string())
        })
        .collect();
    format!("{name},({},{},{})", scaled[0], scaled[1], scaled[2])
}

/// Returns the representation entity id linked to a product definition shape.
fn shape_representation_for_definition(exchange: &Exchange, pds_id: u32) -> Option<u32> {
    let marker = "SHAPE_DEFINITION_REPRESENTATION(";
    for (_, body) in &exchange.entities {
        let Some(start) = body.find(marker) else {
            continue;
        };
        let Ok(refs) = top_level_entity_refs(&body[start + marker.len()..]) else {
            continue;
        };
        if refs.first() == Some(&pds_id) && refs.len() >= 2 {
            return Some(refs[1]);
        }
    }
    None
}

fn top_level_entity_refs(text: &str) -> Result<Vec<u32>, String> {
    let bytes = text.as_bytes();
    let mut refs = Vec::new();
    let mut index = 0usize;
    let mut depth = 0i32;
    while index < bytes.len() {
        if depth == 0 && bytes[index] == b'#' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > index + 1 {
                let id: u32 = text[index + 1..end]
                    .parse()
                    .map_err(|_| "shape definition references are damaged".to_string())?;
                refs.push(id);
            }
            index = end;
            continue;
        }
        match bytes[index] {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
        index += 1;
    }
    Ok(refs)
}

fn entity_named<'a>(exchange: &'a Exchange, prefix: &str) -> Option<(u32, &'a str)> {
    exchange
        .entities
        .iter()
        .find(|(_, body)| body.starts_with(prefix))
        .map(|(id, body)| (*id, body.as_str()))
}

const REPRESENTATION_TYPE_NAMES: &[&str] = &[
    "ADVANCED_BREP_SHAPE_REPRESENTATION",
    "FACETED_BREP_SHAPE_REPRESENTATION",
    "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
    "SHAPE_REPRESENTATION",
];

fn body_starts_with_type(body: &str, type_name: &str) -> bool {
    if !body.starts_with(type_name) {
        return false;
    }
    let bytes = body.as_bytes();
    let mut index = type_name.len();
    index = skip_step_whitespace(bytes, index);
    index < bytes.len() && bytes[index] == b'('
}

fn representation_entity(exchange: &Exchange) -> Option<(u32, &str)> {
    exchange.entities.iter().find_map(|(id, body)| {
        REPRESENTATION_TYPE_NAMES
            .iter()
            .any(|name| body_starts_with_type(body, name))
            .then_some((*id, body.as_str()))
    })
}

/// Returns the id when the linked representation can host placement items.
fn placeable_linked_shape_representation(
    exchange: &Exchange,
    id: u32,
) -> Result<Option<u32>, String> {
    let body = exchange
        .entities
        .iter()
        .find(|(entity, _)| *entity == id)
        .map(|(_, body)| body.as_str())
        .ok_or("vendor shape representation is missing")?;
    let recognised = REPRESENTATION_TYPE_NAMES
        .iter()
        .any(|name| body_starts_with_type(body, name));
    if !recognised {
        return Ok(None);
    }
    shape_representation_items_span(body)?;
    Ok(Some(id))
}

fn solid_id(exchange: &Exchange) -> Option<u32> {
    entity_named(exchange, "MANIFOLD_SOLID_BREP(")
        .map(|(id, _)| id)
        .or_else(|| entity_named(exchange, "CLOSED_SHELL(").map(|(id, _)| id))
}

/// Append a vendor body to a board [`StepWriter`] and return product links.
pub fn append_body(
    doc: &mut impl StepWriter,
    exchange: Exchange,
    part_name: &str,
) -> Result<VendorLinks, String> {
    let start = doc.next_id();
    let mut renumbered = compact_renumber(exchange, start);
    let scale = unit_scale_to_mm(&renumbered);
    scale_cartesian_points(&mut renumbered, scale);

    let existing_product = entity_named(&renumbered, "PRODUCT(").map(|(id, _)| id);
    let existing_pd = entity_named(&renumbered, "PRODUCT_DEFINITION(").map(|(id, _)| id);
    let existing_pds = entity_named(&renumbered, "PRODUCT_DEFINITION_SHAPE(").map(|(id, _)| id);
    let linked_shape = existing_pds
        .and_then(|pds| shape_representation_for_definition(&renumbered, pds))
        .or_else(|| representation_entity(&renumbered).map(|(id, _)| id));
    let existing_shape = match linked_shape {
        Some(id) => placeable_linked_shape_representation(&renumbered, id)?,
        None => None,
    };
    let solid = solid_id(&renumbered);

    for (id, body) in &renumbered.entities {
        doc.push_entity(*id, body)?;
    }

    let safe = part_name.replace('\'', "''");
    let product = if let Some(id) = existing_product {
        id
    } else {
        doc.add(&format!(
            "PRODUCT('{safe}','{safe}','',('Mechanical Design'))"
        ))?
    };
    let product_definition = if let Some(id) = existing_pd {
        id
    } else {
        let formation = doc.add(&format!(
            "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#{product},.NOT_KNOWN.)"
        ))?;
        let context = doc.add(&format!("PRODUCT_CONTEXT('',#{product},'mechanical')"))?;
        doc.add(&format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{context})"
        ))?
    };
    let product_definition_shape = if let Some(id) = existing_pds {
        id
    } else {
        doc.add(&format!(
            "PRODUCT_DEFINITION_SHAPE('','',#{product_definition})"
        ))?
    };

    let shape_representation = if let Some(id) = existing_shape {
        id
    } else {
        let solid = solid.ok_or("the model file holds no solid the export can place")?;
        let rep = doc.add(&format!("SHAPE_REPRESENTATION('{safe}',(#{solid}),#7)"))?;
        doc.add(&format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{product_definition_shape},#{rep})"
        ))?;
        rep
    };

    Ok(VendorLinks {
        product,
        product_definition,
        product_definition_shape,
        shape_representation,
    })
}

/// Write one placed-part occurrence under the board assembly.
///
/// Returns the board-side placement entity id so the caller can list it in the
/// board shape representation items.
pub fn write_occurrence(
    doc: &mut impl StepWriter,
    board: &BoardAssemblyContext,
    links: &VendorLinks,
    matrix: &[f64; 16],
    part_name: &str,
) -> Result<u32, String> {
    let safe = part_name.replace('\'', "''");
    let vendor_shape_body = doc
        .entity_body(links.shape_representation)
        .ok_or("vendor shape representation is missing")?;
    shape_representation_items_span(&vendor_shape_body)?;
    let board_placement = placement_from_matrix(doc, matrix)?;
    let global_origin = doc.point((0.0, 0.0, 0.0))?;
    let vendor_origin = doc.add(&format!(
        "AXIS2_PLACEMENT_3D('',#{global_origin},#{axis},#{reference})",
        axis = board.axis,
        reference = board.reference
    ))?;
    doc.set_entity(
        links.shape_representation,
        &append_shape_representation_item(&vendor_shape_body, vendor_origin)?,
    )?;
    let transform = doc.add(&format!(
        "ITEM_DEFINED_TRANSFORMATION('','',#{board_placement},#{vendor_origin})"
    ))?;
    let vendor_shape = links.shape_representation;
    let relation = doc.add(&format!(
        "(REPRESENTATION_RELATIONSHIP('','',#{board_rep},#{vendor_shape}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{transform}) SHAPE_REPRESENTATION_RELATIONSHIP())",
        board_rep = board.shape_representation
    ))?;
    let occurrence = doc.add(&format!(
        "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{safe}','','',#{board_def},#{vendor_def},'{safe}')",
        board_def = board.product_definition,
        vendor_def = links.product_definition
    ))?;
    let occurrence_shape = doc.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{occurrence})"))?;
    doc.add(&format!(
        "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{relation},#{occurrence_shape})"
    ))?;
    Ok(board_placement)
}

fn append_shape_representation_item(body: &str, item: u32) -> Result<String, String> {
    let (open_paren, close_paren) = shape_representation_items_span(body)?;
    let before = &body[..=open_paren];
    let inside = body[open_paren + 1..close_paren].trim();
    let after = &body[close_paren..];
    let inside = if inside.is_empty() {
        format!("#{item}")
    } else {
        format!("{inside},#{item}")
    };
    Ok(format!("{before}{inside}{after}"))
}

/// Each `#id` in the first items list of a shape representation record body.
#[cfg(test)]
pub(crate) fn shape_representation_item_ids(body: &str) -> Result<Vec<u32>, String> {
    let (open_paren, close_paren) = shape_representation_items_span(body)?;
    top_level_entity_refs(&body[open_paren + 1..close_paren])
}

/// The two shape representation entity ids in a `REPRESENTATION_RELATIONSHIP` record.
#[cfg(test)]
pub(crate) fn representation_relationship_shape_ids(body: &str) -> Result<(u32, u32), String> {
    let marker = "REPRESENTATION_RELATIONSHIP(";
    let start = body
        .find(marker)
        .ok_or("representation relationship missing")?
        + marker.len();
    let tail = body
        .get(start..)
        .ok_or("representation relationship missing")?;
    let close = tail
        .find(')')
        .ok_or("representation relationship missing")?;
    let refs = top_level_entity_refs(&tail[..close])?;
    if refs.len() != 2 {
        return Err("representation relationship must name two shape representations".into());
    }
    Ok((refs[0], refs[1]))
}

fn shape_representation_items_span(body: &str) -> Result<(usize, usize), String> {
    let type_open = REPRESENTATION_TYPE_NAMES
        .iter()
        .find_map(|name| {
            if !body_starts_with_type(body, name) {
                return None;
            }
            let bytes = body.as_bytes();
            let mut index = name.len();
            index = skip_step_whitespace(bytes, index);
            (index < bytes.len() && bytes[index] == b'(').then_some(index)
        })
        .ok_or("shape representation items are missing")?;
    let mut index = type_open + 1;
    index = skip_step_argument(body, index)?;
    let bytes = body.as_bytes();
    index = skip_step_whitespace(bytes, index);
    if index >= bytes.len() || bytes[index] != b',' {
        return Err("shape representation items are missing".into());
    }
    index += 1;
    index = skip_step_whitespace(bytes, index);
    if index >= bytes.len() || bytes[index] != b'(' {
        return Err("shape representation items are missing".into());
    }
    let open_paren = index;
    index = skip_step_argument(body, index)?;
    let close_paren = index.saturating_sub(1);
    Ok((open_paren, close_paren))
}

fn skip_step_whitespace(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// Whitespace and `/* */` segments between `ENDSEC` and its closing semicolon.
fn skip_step_whitespace_and_block_comments(bytes: &[u8], mut index: usize) -> usize {
    loop {
        index = skip_step_whitespace(bytes, index);
        if index + 1 < bytes.len() && bytes[index] == b'/' && bytes[index + 1] == b'*' {
            index += 2;
            while index + 1 < bytes.len() {
                if bytes[index] == b'*' && bytes[index + 1] == b'/' {
                    index += 2;
                    break;
                }
                index += 1;
            }
            continue;
        }
        break;
    }
    index
}

fn skip_step_quoted_string(body: &str, mut index: usize) -> Result<usize, String> {
    let bytes = body.as_bytes();
    index = skip_step_whitespace(bytes, index);
    if index >= bytes.len() || bytes[index] != b'\'' {
        return Err("shape representation items are missing".into());
    }
    index += 1;
    while index < bytes.len() {
        if bytes[index] == b'\'' {
            index += 1;
            if index < bytes.len() && bytes[index] == b'\'' {
                index += 1;
                continue;
            }
            return Ok(index);
        }
        index += 1;
    }
    Err("shape representation items are missing".into())
}

fn skip_step_argument(body: &str, mut index: usize) -> Result<usize, String> {
    let bytes = body.as_bytes();
    index = skip_step_whitespace(bytes, index);
    if index >= bytes.len() {
        return Err("shape representation items are missing".into());
    }
    match bytes[index] {
        b'\'' => skip_step_quoted_string(body, index),
        b'(' => {
            let mut depth = 0usize;
            while index < bytes.len() {
                match bytes[index] {
                    b'\'' => index = skip_step_quoted_string(body, index)?,
                    b'(' => {
                        depth += 1;
                        index += 1;
                    }
                    b')' => {
                        depth = depth.saturating_sub(1);
                        index += 1;
                        if depth == 0 {
                            return Ok(index);
                        }
                    }
                    _ => index += 1,
                }
            }
            Err("shape representation items are missing".into())
        }
        b'#' => {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            Ok(index)
        }
        _ => {
            while index < bytes.len() && bytes[index] != b',' && bytes[index] != b')' {
                index += 1;
            }
            Ok(index)
        }
    }
}

fn placement_from_matrix(doc: &mut impl StepWriter, matrix: &[f64; 16]) -> Result<u32, String> {
    let origin = apply_matrix(matrix, [0.0, 0.0, 0.0]);
    let x = apply_matrix(matrix, [1.0, 0.0, 0.0]);
    let z = apply_matrix(matrix, [0.0, 0.0, 1.0]);
    let x_dir = normalize(sub(x, origin));
    let z_dir = normalize(sub(z, origin));
    let point = doc.point((origin[0], origin[1], origin[2]))?;
    let z_id = doc.direction(z_dir)?;
    let x_id = doc.direction(x_dir)?;
    doc.add(&format!("AXIS2_PLACEMENT_3D('',#{point},#{z_id},#{x_id})"))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn normalize(v: [f64; 3]) -> (f64, f64, f64) {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-12 {
        (1.0, 0.0, 0.0)
    } else {
        (v[0] / len, v[1] / len, v[2] / len)
    }
}

/// Minimal STEP writer surface used by [`append_body`] and [`write_occurrence`].
///
/// # Implementations
/// - crates/io/src/lib.rs (`StepDoc`)
/// - crates/io/src/step_merge.rs (`RecordingWriter`, tests only)
pub trait StepWriter {
    fn next_id(&self) -> u32;
    fn add(&mut self, body: &str) -> Result<u32, String>;
    fn push_entity(&mut self, id: u32, body: &str) -> Result<(), String>;
    fn entity_body(&self, id: u32) -> Option<String>;
    fn set_entity(&mut self, id: u32, body: &str) -> Result<(), String>;
    fn point(&mut self, c: (f64, f64, f64)) -> Result<u32, String>;
    fn direction(&mut self, d: (f64, f64, f64)) -> Result<u32, String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn read_fixture(name: &str) -> Result<String, String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        std::fs::read_to_string(path).map_err(|_| format!("fixture {name}"))
    }

    fn collapse_step_whitespace(body: &str) -> String {
        body.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn wrapped_solid_on_one_line(raw: &str) -> String {
        let compact = "#138=MANIFOLD_SOLID_BREP('wrapped_vendor_marker',#137);";
        raw.replace(
            "#138=MANIFOLD_SOLID_BREP('wrapped_vendor_marker',\n#137\n);",
            compact,
        )
        .replace(
            "#138=MANIFOLD_SOLID_BREP('wrapped_vendor_marker',\r\n#137\r\n);",
            compact,
        )
    }

    fn minimal_exchange(records: &str) -> String {
        format!("ISO-10303-21;\nDATA;\n{records}\nENDSEC;\n")
    }

    #[test]
    fn parse_exchange_joins_records_wrapped_over_three_lines() -> Result<(), String> {
        let raw = read_fixture("wrapped_vendor.step")?;
        let wrapped = parse_exchange(&raw)?;
        let one_line = parse_exchange(&wrapped_solid_on_one_line(&raw))?;
        let wrapped_body = wrapped
            .entities
            .iter()
            .find(|(id, _)| *id == 138)
            .map(|(_, body)| body.as_str())
            .ok_or("wrapped solid missing")?;
        let one_line_body = one_line
            .entities
            .iter()
            .find(|(id, _)| *id == 138)
            .map(|(_, body)| body.as_str())
            .ok_or("one line solid missing")?;
        assert_eq!(
            collapse_step_whitespace(wrapped_body),
            collapse_step_whitespace(one_line_body),
            "wrapped and one line solids must match"
        );
        Ok(())
    }

    #[test]
    fn parse_exchange_keeps_a_semicolon_inside_a_quoted_string() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=PRODUCT('semi;\ncolon','semi;colon','',\n(#2))\n;\n#2=APPLICATION_CONTEXT('core data for mechanical design');",
        ))?;
        let body = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 1)
            .map(|(_, body)| body.as_str())
            .ok_or("product missing")?;
        assert_eq!(body, "PRODUCT('semi;colon','semi;colon','',(#2))");
        Ok(())
    }

    #[test]
    fn final_record_without_semicolon_returns_error() -> Result<(), String> {
        match parse_exchange(&minimal_exchange(
            "#1=PRODUCT('n','n','',(#2));\n#2=APPLICATION_CONTEXT('core')",
        )) {
            Err(err) if err.contains("damaged entity record") => Ok(()),
            Err(err) => Err(format!("unexpected message: {err}")),
            Ok(_) => Err("a record with no terminator must fail".into()),
        }
    }

    #[test]
    fn endsec_parsed_as_token_not_text_search() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=PRODUCT('ENDSEC;','trap','',(#2));\n#2=APPLICATION_CONTEXT('core data for mechanical design');",
        ))?;
        assert_eq!(exchange.entities.len(), 2);
        let context = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 2)
            .map(|(_, body)| body.as_str())
            .ok_or("application context missing")?;
        assert!(
            context.starts_with("APPLICATION_CONTEXT("),
            "ENDSEC inside a string must not end the data section: {context}"
        );
        Ok(())
    }

    #[test]
    fn comment_between_tokens_stripped_before_parsing() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1 /* between */ = PRODUCT('n','n','',(#2));\n#2=APPLICATION_CONTEXT('core');",
        ))?;
        let product = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 1)
            .map(|(_, body)| body.as_str())
            .ok_or("product missing")?;
        assert_eq!(product, "PRODUCT('n','n','',(#2))");
        Ok(())
    }

    #[test]
    fn block_comment_between_entity_refs_keeps_separator_space() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=SHAPE_REPRESENTATION('',(#2/*between*/#3));\n#2=CARTESIAN_POINT('',(0,0,0));\n#3=DIRECTION('',(0,0,1));",
        ))?;
        let rep = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 1)
            .map(|(_, body)| body.as_str())
            .ok_or("shape representation missing")?;
        assert!(
            rep.contains("(#2 #3)"),
            "removing a block comment must not join entity refs: {rep}"
        );
        Ok(())
    }

    #[test]
    fn comparison_test_handles_crlf_line_endings() -> Result<(), String> {
        let raw = read_fixture("wrapped_vendor.step")?;
        let raw_lf = raw.replace("\r\n", "\n").replace('\r', "\n");
        let raw_crlf = raw_lf.replace('\n', "\r\n");
        let compact = "#138=MANIFOLD_SOLID_BREP('wrapped_vendor_marker',#137);";
        let collapsed = wrapped_solid_on_one_line(&raw_crlf);
        assert!(
            collapsed.contains(compact),
            "the CRLF helper must collapse the wrapped solid to one line"
        );
        assert_ne!(
            collapsed, raw_crlf,
            "the CRLF helper must change a multiline wrapped solid"
        );
        Ok(())
    }

    #[test]
    fn parse_exchange_keeps_non_ascii_in_product_names() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=PRODUCT('Résistance 10Ω','Résistance 10Ω','',(#2));\n#2=APPLICATION_CONTEXT('core');",
        ))?;
        let product = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 1)
            .map(|(_, body)| body.as_str())
            .ok_or("product missing")?;
        assert_eq!(
            product,
            "PRODUCT('Résistance 10Ω','Résistance 10Ω','',(#2))"
        );
        Ok(())
    }

    #[test]
    fn compact_renumber_keeps_non_ascii_in_product_names() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=PRODUCT('Résistance 10Ω','Résistance 10Ω','',(#2));\n#2=APPLICATION_CONTEXT('core');",
        ))?;
        let compact = compact_renumber(exchange, 100);
        let product = compact
            .entities
            .iter()
            .find(|(_, body)| body.starts_with("PRODUCT("))
            .map(|(_, body)| body.as_str())
            .ok_or("product missing")?;
        assert_eq!(
            product,
            "PRODUCT('Résistance 10Ω','Résistance 10Ω','',(#101))"
        );
        Ok(())
    }

    #[test]
    fn comment_after_last_record_before_endsec_is_ignored() -> Result<(), String> {
        let exchange = parse_exchange(&minimal_exchange(
            "#1=PRODUCT('n','n','',(#2));\n#2=APPLICATION_CONTEXT('core');\n/* end of data */",
        ))?;
        assert_eq!(exchange.entities.len(), 2);
        Ok(())
    }

    #[test]
    fn comment_before_endsec_semicolon_is_allowed() -> Result<(), String> {
        let text = "ISO-10303-21;\nDATA;\n#1=PRODUCT('n','n','',(#2));\n#2=APPLICATION_CONTEXT('core');\nENDSEC /* end of data section */;\n#3=APPLICATION_CONTEXT('after');\n"
            .to_string();
        let exchange = parse_exchange(&text)?;
        assert_eq!(exchange.entities.len(), 2);
        Ok(())
    }

    #[test]
    fn step_merge_renumbers_without_clashing_ids() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("box.step")?)?;
        let compact = compact_renumber(exchange, 1000);
        let ids: Vec<u32> = compact.entities.iter().map(|(id, _)| *id).collect();
        assert!(
            ids.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "merged ids must be consecutive: {:?}",
            ids
        );
        assert_eq!(*ids.first().ok_or("empty")?, 1000);
        let shell_id = compact
            .entities
            .iter()
            .find(|(_, body)| body.starts_with("CLOSED_SHELL("))
            .map(|(id, _)| *id)
            .ok_or("closed shell missing")?;
        let solid_body = compact
            .entities
            .iter()
            .find(|(_, body)| body.starts_with("MANIFOLD_SOLID_BREP("))
            .map(|(_, body)| body.as_str())
            .ok_or("manifold solid missing")?;
        assert!(
            solid_body.contains(&format!("#{shell_id}")),
            "solid must reference the renumbered shell: {solid_body}"
        );
        Ok(())
    }

    #[test]
    fn step_merge_keeps_each_bodys_own_unit() -> Result<(), String> {
        let mm = parse_exchange(&read_fixture("box.step")?)?;
        assert!((unit_scale_to_mm(&mm) - 1.0).abs() < 1e-9);
        let inch = parse_exchange(&read_fixture("inch_box.step")?)?;
        assert!((unit_scale_to_mm(&inch) - 25.4).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn step_merge_refuses_oversized_files() {
        let huge = "ISO-10303-21;\nDATA;\n".to_string()
            + &"#1=CARTESIAN_POINT('',(0,0,0));\n".repeat(500_000);
        assert!(parse_exchange(&huge).is_err());
    }

    #[test]
    fn append_body_handles_a_spaced_advanced_brep_header() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("absr_vendor.step")?)?;
        let spaced = Exchange {
            entities: exchange
                .entities
                .into_iter()
                .map(|(id, body)| {
                    let body = if body.starts_with("ADVANCED_BREP_SHAPE_REPRESENTATION(") {
                        body.replacen(
                            "ADVANCED_BREP_SHAPE_REPRESENTATION(",
                            "ADVANCED_BREP_SHAPE_REPRESENTATION (",
                            1,
                        )
                    } else {
                        body
                    };
                    (id, body)
                })
                .collect(),
        };
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, spaced, "R3")?;
        let rep_body = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        assert!(
            rep_body.starts_with("ADVANCED_BREP_SHAPE_REPRESENTATION")
                || rep_body.starts_with("ADVANCED_BREP_SHAPE_REPRESENTATION "),
            "occurrence must target the vendor representation: {rep_body}"
        );
        Ok(())
    }

    #[test]
    fn compact_renumber_fills_gaps_in_vendor_ids() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("absr_vendor.step")?)?;
        let compact = compact_renumber(exchange, 100);
        let ids: Vec<u32> = compact.entities.iter().map(|(id, _)| *id).collect();
        assert!(
            ids.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "merged ids must be consecutive: {:?}",
            ids
        );
        assert_eq!(*ids.first().ok_or("empty")?, 100);
        Ok(())
    }

    #[test]
    fn append_shape_representation_item_handles_spaced_item_list() -> Result<(), String> {
        let body = "SHAPE_REPRESENTATION('part', (#42), #7)";
        let out = append_shape_representation_item(body, 99)?;
        assert!(
            out.contains("(#42,#99)"),
            "the placement entity is listed after the solid: {out}"
        );
        Ok(())
    }

    #[test]
    fn append_shape_representation_item_handles_advanced_brep_representation() -> Result<(), String>
    {
        let body = "ADVANCED_BREP_SHAPE_REPRESENTATION('', (#42,#55), #8)";
        let out = append_shape_representation_item(body, 99)?;
        assert!(
            out.contains("(#42,#55,#99)"),
            "the placement entity is listed after the existing solids: {out}"
        );
        Ok(())
    }

    #[test]
    fn append_body_reuses_advanced_brep_shape_representation() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("absr_vendor.step")?)?;
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, exchange, "R3")?;
        let joined = doc
            .lines
            .iter()
            .map(|(_, body)| body.as_str())
            .chain(std::iter::once(""))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            joined.matches("SHAPE_DEFINITION_REPRESENTATION(").count(),
            1,
            "vendor shape definition must not be duplicated"
        );
        assert_eq!(
            doc.lines
                .iter()
                .filter(|(_, body)| body.starts_with("SHAPE_REPRESENTATION("))
                .count(),
            0,
            "placement must keep the advanced brep representation"
        );
        let rep_body = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        assert!(
            rep_body.starts_with("ADVANCED_BREP_SHAPE_REPRESENTATION("),
            "occurrence must target the vendor representation: {rep_body}"
        );
        let matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let board = BoardAssemblyContext {
            product_definition: 1,
            shape_representation: 2,
            axis: 3,
            reference: 4,
        };
        let board_placement = write_occurrence(&mut doc, &board, &links, &matrix, "R3")?;
        let rep_after = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        let full = doc
            .lines
            .iter()
            .map(|(_, body)| body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let transform_line = full
            .lines()
            .find(|line| line.contains("ITEM_DEFINED_TRANSFORMATION("))
            .ok_or("item defined transformation missing")?;
        let mut transform_refs = Vec::new();
        for fragment in transform_line.split('#').skip(1) {
            let digits: String = fragment
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect();
            if let Ok(id) = digits.parse::<u32>() {
                transform_refs.push(id);
            }
        }
        if transform_refs.len() != 2 {
            return Err("transform must name two placements".into());
        }
        assert_eq!(
            transform_refs[0], board_placement,
            "the board footprint placement is the first transform item"
        );
        assert!(
            rep_after.contains(&format!("#{}", transform_refs[1])),
            "the vendor representation must list its identity placement: {rep_after}"
        );
        let relation = full
            .lines()
            .find(|line| line.contains("REPRESENTATION_RELATIONSHIP("))
            .unwrap_or("");
        assert!(
            relation.contains(&format!("#{}", links.shape_representation)),
            "assembly transform must name the vendor representation"
        );
        Ok(())
    }

    #[test]
    fn append_body_keeps_a_wrapped_vendor_solid_intact() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("wrapped_vendor.step")?)?;
        let solid = exchange
            .entities
            .iter()
            .find(|(id, _)| *id == 138)
            .map(|(_, body)| body.as_str())
            .ok_or("wrapped solid missing")?;
        assert!(
            solid.contains("wrapped_vendor_marker"),
            "the wrapped record must keep the solid name: {solid}"
        );
        assert!(
            solid.contains("#137"),
            "the wrapped record must keep the shell reference: {solid}"
        );
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        append_body(&mut doc, exchange, "R2")?;
        let joined = doc
            .lines
            .iter()
            .map(|(_, body)| body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains("MANIFOLD_SOLID_BREP('wrapped_vendor_marker',#"),
            "board merge must retain the full wrapped solid record: {joined}"
        );
        Ok(())
    }

    #[test]
    fn append_body_lists_identity_placement_on_bare_manifold_vendor() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("offset_box.step")?)?;
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, exchange, "R2")?;
        let matrix = [
            1.0, 0.0, 0.0, 30.0, 0.0, 1.0, 0.0, 15.0, 0.0, 0.0, 1.0, 0.5, 0.0, 0.0, 0.0, 1.0,
        ];
        let board = BoardAssemblyContext {
            product_definition: 1,
            shape_representation: 2,
            axis: 3,
            reference: 4,
        };
        let board_placement = write_occurrence(&mut doc, &board, &links, &matrix, "R2")?;
        let rep_after = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        let items = shape_representation_item_ids(&rep_after)?;
        let full = doc
            .lines
            .iter()
            .map(|(_, body)| body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let transform_line = full
            .lines()
            .find(|line| line.contains("ITEM_DEFINED_TRANSFORMATION("))
            .ok_or("item defined transformation missing")?;
        let mut transform_refs = Vec::new();
        for fragment in transform_line.split('#').skip(1) {
            let digits: String = fragment
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect();
            if let Ok(id) = digits.parse::<u32>() {
                transform_refs.push(id);
            }
        }
        if transform_refs.len() != 2 {
            return Err("transform must name two placements".into());
        }
        assert_eq!(
            transform_refs[0], board_placement,
            "the board footprint placement is the first transform item"
        );
        assert!(
            items.contains(&transform_refs[1]),
            "the bare vendor representation must list its identity placement: {rep_after}"
        );
        Ok(())
    }

    #[test]
    fn append_body_creates_shape_representation_for_other_linked_rep_type() -> Result<(), String> {
        let exchange = Exchange {
            entities: vec![
                (1, "PRODUCT('part','part','',(#2))".into()),
                (2, "PRODUCT_CONTEXT('',#1,'mechanical')".into()),
                (
                    3,
                    "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#1,.NOT_KNOWN.)"
                        .into(),
                ),
                (4, "PRODUCT_DEFINITION('design','',#3,#2)".into()),
                (5, "PRODUCT_DEFINITION_SHAPE('','',#4)".into()),
                (
                    6,
                    "GEOMETRICALLY_BOUNDED_SURFACE_SHAPE_REPRESENTATION('',(#8),#9)".into(),
                ),
                (7, "AXIS2_PLACEMENT_3D('',#9,#10,#11)".into()),
                (8, "MANIFOLD_SOLID_BREP('surf',#12)".into()),
                (9, "CARTESIAN_POINT('',(0.,0.,0.))".into()),
                (10, "DIRECTION('',(0.,0.,1.))".into()),
                (11, "DIRECTION('',(1.,0.,0.))".into()),
                (12, "CLOSED_SHELL('',(#13))".into()),
                (13, "ADVANCED_FACE('',(#14),#15,.T.)".into()),
                (14, "FACE_OUTER_BOUND('',#16,.T.)".into()),
                (15, "PLANE('',#17)".into()),
                (16, "EDGE_LOOP('',(#18))".into()),
                (17, "AXIS2_PLACEMENT_3D('',#9,#10,#11)".into()),
                (18, "ORIENTED_EDGE('',*,*,#19,.T.)".into()),
                (19, "EDGE_CURVE('',#20,#20,#21,.T.)".into()),
                (20, "VERTEX_POINT('',#9)".into()),
                (21, "LINE('',#9,#22)".into()),
                (22, "VECTOR('',#10,1.)".into()),
                (23, "SHAPE_DEFINITION_REPRESENTATION(#5,#6)".into()),
            ],
        };
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, exchange, "R5")?;
        let rep_body = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        assert!(
            rep_body.starts_with("SHAPE_REPRESENTATION("),
            "placement must use a new shape representation: {rep_body}"
        );
        let items = shape_representation_item_ids(&rep_body)?;
        assert_eq!(
            items.len(),
            1,
            "the new representation must list the vendor solid once"
        );
        let solid_body = doc.entity_body(items[0]).ok_or("vendor solid missing")?;
        assert!(
            solid_body.starts_with("MANIFOLD_SOLID_BREP("),
            "the listed item must be the vendor solid: {solid_body}"
        );
        Ok(())
    }

    #[test]
    fn append_body_reuses_manifold_surface_shape_representation() -> Result<(), String> {
        let exchange = Exchange {
            entities: vec![
                (1, "PRODUCT('part','part','',(#2))".into()),
                (2, "PRODUCT_CONTEXT('',#1,'mechanical')".into()),
                (
                    3,
                    "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#1,.NOT_KNOWN.)"
                        .into(),
                ),
                (4, "PRODUCT_DEFINITION('design','',#3,#2)".into()),
                (5, "PRODUCT_DEFINITION_SHAPE('','',#4)".into()),
                (
                    6,
                    "MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#7,#8),#9)".into(),
                ),
                (7, "AXIS2_PLACEMENT_3D('',#9,#10,#11)".into()),
                (8, "MANIFOLD_SOLID_BREP('surf',#12)".into()),
                (9, "CARTESIAN_POINT('',(0.,0.,0.))".into()),
                (10, "DIRECTION('',(0.,0.,1.))".into()),
                (11, "DIRECTION('',(1.,0.,0.))".into()),
                (12, "CLOSED_SHELL('',(#13))".into()),
                (13, "ADVANCED_FACE('',(#14),#15,.T.)".into()),
                (14, "FACE_OUTER_BOUND('',#16,.T.)".into()),
                (15, "PLANE('',#17)".into()),
                (16, "EDGE_LOOP('',(#18))".into()),
                (17, "AXIS2_PLACEMENT_3D('',#9,#10,#11)".into()),
                (18, "ORIENTED_EDGE('',*,*,#19,.T.)".into()),
                (19, "EDGE_CURVE('',#20,#20,#21,.T.)".into()),
                (20, "VERTEX_POINT('',#9)".into()),
                (21, "LINE('',#9,#22)".into()),
                (22, "VECTOR('',#10,1.)".into()),
                (23, "SHAPE_DEFINITION_REPRESENTATION(#5,#6)".into()),
            ],
        };
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, exchange, "R4")?;
        let rep_body = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        assert!(
            body_starts_with_type(&rep_body, "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"),
            "occurrence must target the vendor representation: {rep_body}"
        );
        Ok(())
    }

    #[test]
    fn append_body_reuses_faceted_brep_shape_representation() -> Result<(), String> {
        let exchange = parse_exchange(&read_fixture("faceted_vendor.step")?)?;
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let links = append_body(&mut doc, exchange, "R3")?;
        let rep_body = doc
            .entity_body(links.shape_representation)
            .ok_or("vendor representation missing")?;
        assert!(
            rep_body.starts_with("FACETED_BREP_SHAPE_REPRESENTATION("),
            "occurrence must target the vendor representation: {rep_body}"
        );
        let matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let board = BoardAssemblyContext {
            product_definition: 1,
            shape_representation: 2,
            axis: 3,
            reference: 4,
        };
        write_occurrence(&mut doc, &board, &links, &matrix, "R3")?;
        Ok(())
    }

    #[test]
    fn append_body_rejects_unplaceable_vendor_representation_before_writing() -> Result<(), String>
    {
        let exchange = Exchange {
            entities: vec![
                (1, "PRODUCT('part','part','',(#2))".into()),
                (2, "PRODUCT_CONTEXT('',#1,'mechanical')".into()),
                (
                    3,
                    "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#1,.NOT_KNOWN.)"
                        .into(),
                ),
                (4, "PRODUCT_DEFINITION('design','',#3,#2)".into()),
                (5, "PRODUCT_DEFINITION_SHAPE('','',#4)".into()),
                (6, "SHAPE_REPRESENTATION('part',#7)".into()),
                (7, "SHAPE_DEFINITION_REPRESENTATION(#5,#6)".into()),
            ],
        };
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 500,
        };
        let before = doc.lines.len();
        let result = append_body(&mut doc, exchange, "R1");
        assert!(
            result.is_err(),
            "representations without item lists must be rejected"
        );
        assert_eq!(
            before,
            doc.lines.len(),
            "vendor entities must not be written when placement cannot succeed"
        );
        Ok(())
    }

    #[test]
    fn write_occurrence_skips_assembly_when_items_cannot_be_updated() -> Result<(), String> {
        let mut doc = RecordingWriter {
            lines: vec![(10, "SHAPE_REPRESENTATION('x',#7)".to_string())],
            next: 11,
        };
        let links = VendorLinks {
            product: 1,
            product_definition: 2,
            product_definition_shape: 3,
            shape_representation: 10,
        };
        let matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let board = BoardAssemblyContext {
            product_definition: 4,
            shape_representation: 5,
            axis: 6,
            reference: 7,
        };
        let result = write_occurrence(&mut doc, &board, &links, &matrix, "R2");
        assert!(result.is_err(), "missing item list must fail");
        let joined = doc
            .lines
            .iter()
            .map(|(_, body)| body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !joined.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE"),
            "occurrence records must not be written when placement items fail"
        );
        Ok(())
    }

    #[test]
    fn recording_writer_point_and_direction_close_their_entities() -> Result<(), String> {
        let mut doc = RecordingWriter {
            lines: Vec::new(),
            next: 1,
        };
        doc.point((1.0, 2.0, 3.0))?;
        doc.direction((0.0, 0.0, 1.0))?;
        let point_body = doc
            .lines
            .iter()
            .find(|(id, _)| *id == 1)
            .map(|(_, body)| body.as_str())
            .ok_or("point entity missing")?;
        let dir_body = doc
            .lines
            .iter()
            .find(|(id, _)| *id == 2)
            .map(|(_, body)| body.as_str())
            .ok_or("direction entity missing")?;
        assert_eq!(point_body, "CARTESIAN_POINT('',(1,2,3))");
        assert_eq!(dir_body, "DIRECTION('',(0,0,1))");
        Ok(())
    }

    struct RecordingWriter {
        lines: Vec<(u32, String)>,
        next: u32,
    }

    /// Contract: crates/io/src/step_merge.rs
    impl StepWriter for RecordingWriter {
        fn next_id(&self) -> u32 {
            self.next
        }
        fn add(&mut self, body: &str) -> Result<u32, String> {
            let id = self.next;
            self.next += 1;
            self.lines.push((id, body.to_string()));
            Ok(id)
        }
        fn push_entity(&mut self, id: u32, body: &str) -> Result<(), String> {
            self.lines.push((id, body.to_string()));
            if id >= self.next {
                self.next = id + 1;
            }
            Ok(())
        }
        fn entity_body(&self, id: u32) -> Option<String> {
            self.lines
                .iter()
                .find(|(entity, _)| *entity == id)
                .map(|(_, body)| body.clone())
        }
        fn set_entity(&mut self, id: u32, body: &str) -> Result<(), String> {
            let row = self
                .lines
                .iter_mut()
                .find(|(entity, _)| *entity == id)
                .ok_or("entity id is out of range")?;
            row.1 = body.to_string();
            Ok(())
        }
        fn point(&mut self, c: (f64, f64, f64)) -> Result<u32, String> {
            self.add(&format!("CARTESIAN_POINT('',({},{},{}))", c.0, c.1, c.2))
        }
        fn direction(&mut self, d: (f64, f64, f64)) -> Result<u32, String> {
            self.add(&format!("DIRECTION('',({},{},{}))", d.0, d.1, d.2))
        }
    }
}
