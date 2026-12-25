//! SolidCraft board export and interchange test helpers.
//! Frame: millimetres, Z up, right-handed, same as [`crate::BoardMesh`].
//! # What survives exchange
//! - Designators, values, footprints, model paths, meshes, colour, hierarchy, transforms.
//! - Unknown top-level and metadata keys stay in the JSON.
//! # What does not survive
//! - Nets, tracks, pad numbers, copper connectivity, schematic text, CAD history, UI state.
//! # Dependencies
//! - crates/io/src/board_mesh.rs (board export meshes)
//! - crates/io/src/solidcraft_format.rs (JSON and container I/O)
//! # Do not
//! - Do not link SolidCraft crates from this crate; fixtures and optional SolidCraft-side scripts check compatibility instead.
mod board;
mod exchange;

pub use board::{
    SOLIDCRAFT_FORMAT, SOLIDCRAFT_METADATA_KEY, SOLIDCRAFT_SCHEMA, SolidcraftLayers,
    solidcraft_board,
};
pub use exchange::{
    Bounds, PartSnapshot, bounds_close, design_as_value, designs_equal, part_snapshots,
    solidcraft_counts, transforms_close,
};
