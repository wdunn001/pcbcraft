//! Checks that toolpaths are not closer than the tool diameter plus clearance.
//!
//! Context: issue 621. When planning multiple toolpaths, paths that are too
//! close can cause the tool to crash into adjacent paths. This check measures
//! the centre-line distance between all pairs of segments from different paths
//! and reports when the gap is too small.
//!
//! # Rules
//! - One finding per pair of segments that violates the minimum gap.
//! - Segments from the same path_id are ignored (they are part of the same toolpath).
//! - The minimum gap is tool_diameter_mm + clearance_mm.
//! - Returns at most 50 findings to avoid overwhelming the report.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`Finding`)
//! - crates/geom/src/lib.rs (`point_segment`, `segment_distance`)
//!
//! # Do not
//! - Call this from `drc()`; it takes segments as a parameter, not a Project reference.
//!   The `cam.isolation_paths` command runs it on the first-pass isolation rings and
//!   applies the project severity there.
//! - Report segments from the same path_id; they are not a gap issue.

use super::{Finding, FindingMarkers};
use pcbcraft_geom::segment_distance;

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(test)]
static CANDIDATE_CELL_ENTRY_EXAMINES: AtomicUsize = AtomicUsize::new(0);

/// Reference to one segment of a toolpath.
///
/// # Rules
/// - `from` and `to` are centre-line coordinates in millimetres.
/// - `path_id` identifies which toolpath this segment belongs to.
///
/// # Dependencies
/// - crates/rules/src/lib.rs (exported there)
///
/// # Do not
/// - Use this to store geometry; it is a lightweight reference.
#[derive(Clone, Debug)]
pub struct ToolpathSegmentRef {
    /// Start of the segment, as x and y in millimetres.
    pub from: [f64; 2],
    /// End of the segment, as x and y in millimetres.
    pub to: [f64; 2],
    /// The toolpath this segment belongs to; segments with the same id are never compared.
    pub path_id: u32,
}

/// Segments whose grown box covers more than this many cells are compared with
/// every other segment instead of being listed in each cell.
const WIDE_ITEM_CELLS: usize = 4096;

/// Uniform grid for segment pairs that could violate the minimum gap.
struct SegmentGrid {
    cell: f64,
    min: [f64; 2],
    cols: usize,
    rows: usize,
    cells: Vec<Vec<usize>>,
    wide: Vec<usize>,
}

impl SegmentGrid {
    fn new(segments: &[ToolpathSegmentRef], margin: f64) -> SegmentGrid {
        let mut low = [f64::INFINITY, f64::INFINITY];
        let mut high = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for segment in segments {
            let (segment_low, segment_high) = segment_span(segment);
            low[0] = low[0].min(segment_low[0]);
            low[1] = low[1].min(segment_low[1]);
            high[0] = high[0].max(segment_high[0]);
            high[1] = high[1].max(segment_high[1]);
        }
        if !low[0].is_finite()
            || !high[0].is_finite()
            || !low[1].is_finite()
            || !high[1].is_finite()
        {
            low = [0.0, 0.0];
            high = [0.0, 0.0];
        }
        let cell = (2.0 * margin).max(1.0);
        let cols = ((((high[0] - low[0]) / cell).ceil() as usize) + 1).clamp(1, 4096);
        let rows = ((((high[1] - low[1]) / cell).ceil() as usize) + 1).clamp(1, 4096);
        let mut grid = SegmentGrid {
            cell,
            min: low,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            wide: Vec::new(),
        };
        for (index, segment) in segments.iter().enumerate() {
            let (segment_low, segment_high) = segment_span(segment);
            let grown_low = [segment_low[0] - margin, segment_low[1] - margin];
            let grown_high = [segment_high[0] + margin, segment_high[1] + margin];
            grid.insert(index, grown_low, grown_high);
        }
        grid
    }

    fn column(&self, x: f64) -> usize {
        let width = self.cols.saturating_sub(1) as f64;
        (((x - self.min[0]) / self.cell).floor()).clamp(0.0, width) as usize
    }

    fn row(&self, y: f64) -> usize {
        let height = self.rows.saturating_sub(1) as f64;
        (((y - self.min[1]) / self.cell).floor()).clamp(0.0, height) as usize
    }

    fn insert(&mut self, index: usize, low: [f64; 2], high: [f64; 2]) {
        let (first, last) = (self.column(low[0]), self.column(high[0]));
        let (bottom, top) = (self.row(low[1]), self.row(high[1]));
        let count = (last - first + 1).saturating_mul(top - bottom + 1);
        if count > WIDE_ITEM_CELLS {
            self.wide.push(index);
            return;
        }
        for y in bottom..=top {
            for x in first..=last {
                self.cells[y * self.cols + x].push(index);
            }
        }
    }

    fn is_wide(&self, index: usize) -> bool {
        self.wide.contains(&index)
    }

    /// Spatial neighbour indices for one segment, only `other > item` and different `path_id`.
    fn candidates_for_segment(
        &self,
        item: usize,
        margin: f64,
        segments: &[ToolpathSegmentRef],
    ) -> Vec<usize> {
        let path_id = segments[item].path_id;
        let mut candidates = Vec::new();
        if self.is_wide(item) {
            for (other, segment) in segments.iter().enumerate().skip(item + 1) {
                if segment.path_id != path_id {
                    candidates.push(other);
                }
            }
            return candidates;
        }
        let segment = &segments[item];
        let (segment_low, segment_high) = segment_span(segment);
        let grown_low = [segment_low[0] - margin, segment_low[1] - margin];
        let grown_high = [segment_high[0] + margin, segment_high[1] + margin];
        let (first, last) = (self.column(grown_low[0]), self.column(grown_high[0]));
        let (bottom, top) = (self.row(grown_low[1]), self.row(grown_high[1]));
        for y in bottom..=top {
            for x in first..=last {
                for &other in &self.cells[y * self.cols + x] {
                    #[cfg(test)]
                    CANDIDATE_CELL_ENTRY_EXAMINES.fetch_add(1, Ordering::SeqCst);
                    if other <= item || segments[other].path_id == path_id {
                        continue;
                    }
                    candidates.push(other);
                }
            }
        }
        for &wide_item in &self.wide {
            if wide_item > item && segments[wide_item].path_id != path_id {
                candidates.push(wide_item);
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        candidates
    }

    fn pair_count(&self, segments: &[ToolpathSegmentRef], margin: f64) -> usize {
        (0..segments.len())
            .map(|item| self.candidates_for_segment(item, margin, segments).len())
            .sum()
    }
}

fn segment_span(segment: &ToolpathSegmentRef) -> ([f64; 2], [f64; 2]) {
    (
        [
            segment.from[0].min(segment.to[0]),
            segment.from[1].min(segment.to[1]),
        ],
        [
            segment.from[0].max(segment.to[0]),
            segment.from[1].max(segment.to[1]),
        ],
    )
}

/// How many segment pairs the spatial index hands to the exact gap test.
///
/// `spatial_index_on_a_dense_board_does_not_compare_every_pair` checks pair count on
/// large boards; `toolpath_gap_findings_on_a_dense_large_board_finishes_within_its_budget`
/// times the full check on the same style of layout.
pub fn toolpath_gap_pair_candidates(
    segments: &[ToolpathSegmentRef],
    minimum_gap_mm: f64,
) -> (usize, usize) {
    if segments.is_empty() {
        return (0, 0);
    }
    let margin = if minimum_gap_mm.is_finite() {
        minimum_gap_mm.max(0.0)
    } else {
        0.0
    };
    let grid = SegmentGrid::new(segments, margin);
    (grid.pair_count(segments, margin), segments.len())
}

/// Find toolpath gaps that are too small for the tool and clearance.
///
/// # Rules
/// - Severity is "warning"; code is "toolpath_gap".
/// - Returns empty when no segments are too close.
/// - Returns at most 50 findings.
/// - Uses a spatial index so large boards are checked without comparing every pair.
///
/// # Dependencies
/// - crates/geom/src/lib.rs (`segment_distance`)
///
/// # Do not
/// - Call this from `drc()`; it is a standalone check for the Manufacture workspace.
pub fn toolpath_gap_findings(
    segments: &[ToolpathSegmentRef],
    tool_diameter_mm: f64,
    clearance_mm: f64,
) -> Vec<Finding> {
    let minimum = tool_diameter_mm + clearance_mm;
    let margin = if minimum.is_finite() {
        minimum.max(0.0)
    } else {
        0.0
    };
    let grid = SegmentGrid::new(segments, margin);
    let mut result = vec![];

    #[cfg(test)]
    CANDIDATE_CELL_ENTRY_EXAMINES.store(0, Ordering::SeqCst);

    for (i, a) in segments.iter().enumerate() {
        if result.len() >= 50 {
            break;
        }
        let candidates = grid.candidates_for_segment(i, margin, segments);
        for j in candidates {
            let b = &segments[j];
            let dist = segment_distance(
                pcbcraft_geom::Point::new(a.from[0], a.from[1]),
                pcbcraft_geom::Point::new(a.to[0], a.to[1]),
                pcbcraft_geom::Point::new(b.from[0], b.from[1]),
                pcbcraft_geom::Point::new(b.to[0], b.to[1]),
            );
            if dist < minimum - 1e-6 {
                let at_x = (a.from[0] + a.to[0] + b.from[0] + b.to[0]) / 4.0;
                let at_y = (a.from[1] + a.to[1] + b.from[1] + b.to[1]) / 4.0;
                result.push(Finding {
                    code: "toolpath_gap",
                    severity: "warning".to_owned(),
                    message: format!(
                        "Toolpath gap near {:.2}, {:.2} mm is {:.3} mm; need at least {:.3} mm (tool {:.3} mm + clearance {:.3} mm)",
                        at_x, at_y, dist, minimum, tool_diameter_mm, clearance_mm
                    ),
                    objects: vec![],
                    hint: Some("Move the toolpaths apart or reduce the clearance.".into()),
                    markers: FindingMarkers {
                        place_mm: Some([at_x, at_y]),
                        ..FindingMarkers::default()
                    },
                });
                if result.len() >= 50 {
                    return result;
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    fn seg(from: [f64; 2], to: [f64; 2], id: u32) -> ToolpathSegmentRef {
        ToolpathSegmentRef {
            from,
            to,
            path_id: id,
        }
    }

    #[test]
    fn a_toolpath_closer_than_the_tool_is_a_finding() {
        let segments = vec![
            seg([0.0, 0.0], [10.0, 0.0], 1),
            seg([0.0, 0.4], [10.0, 0.4], 2),
        ];
        // The least gap is 0.5 mm tool + 0.1 mm clearance = 0.6 mm; these sit 0.4 mm apart.
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "toolpath_gap");
        assert!(findings[0].message.contains("0.400 mm"));
        assert_eq!(findings[0].markers.place_mm, Some([5.0, 0.2]));
    }

    #[test]
    fn parallel_paths_wider_than_the_tool_are_clean() {
        let segments = vec![
            seg([0.0, 0.0], [10.0, 0.0], 1),
            seg([0.0, 2.0], [10.0, 2.0], 2),
        ];
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert!(findings.is_empty());
    }

    #[test]
    fn touching_paths_of_the_same_path_id_are_ignored() {
        let segments = vec![
            seg([0.0, 0.0], [5.0, 0.0], 1),
            seg([5.0, 0.0], [10.0, 0.0], 1),
        ];
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert!(findings.is_empty());
    }

    #[test]
    fn crossing_paths_are_a_finding() {
        let segments = vec![
            seg([0.0, 0.0], [10.0, 10.0], 1),
            seg([0.0, 10.0], [10.0, 0.0], 2),
        ];
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "toolpath_gap");
    }

    fn scatter_toolpaths(seed: u64, count: usize) -> Vec<ToolpathSegmentRef> {
        let mut state = seed | 1;
        let mut next = |limit: f64| -> f64 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 33) as f64 / (u32::MAX as f64)) * limit
        };
        let mut segments = Vec::with_capacity(count);
        for index in 0..count {
            let path_id = 1 + (index % 17) as u32;
            let start = [next(180.0), next(120.0)];
            let along = next(8.0) + 0.5;
            let end = [start[0] + along, start[1] + next(4.0) - 2.0];
            segments.push(seg(start, end, path_id));
        }
        segments
    }

    fn full_scan_count(segments: &[ToolpathSegmentRef], minimum: f64) -> usize {
        let mut hits = 0;
        for (i, a) in segments.iter().enumerate() {
            for b in segments.iter().skip(i + 1) {
                if a.path_id == b.path_id {
                    continue;
                }
                let dist = segment_distance(
                    pcbcraft_geom::Point::new(a.from[0], a.from[1]),
                    pcbcraft_geom::Point::new(a.to[0], a.to[1]),
                    pcbcraft_geom::Point::new(b.from[0], b.from[1]),
                    pcbcraft_geom::Point::new(b.to[0], b.to[1]),
                );
                if dist < minimum - 1e-6 {
                    hits += 1;
                }
            }
        }
        hits
    }

    /// The grid never skips a pair the exact gap test would report.
    #[test]
    fn spatial_index_finds_the_same_gaps_as_a_full_scan() -> Result<(), String> {
        grid_check_still_matches_full_scan()
    }

    #[test]
    fn grid_check_still_matches_full_scan() -> Result<(), String> {
        for seed in 1..=32 {
            let segments = scatter_toolpaths(seed, 200);
            let minimum = 0.6;
            let grid = SegmentGrid::new(&segments, minimum);
            let mut reported = std::collections::BTreeSet::new();
            for i in 0..segments.len() {
                for j in grid.candidates_for_segment(i, minimum, &segments) {
                    reported.insert((i, j));
                }
            }
            for (i, a) in segments.iter().enumerate() {
                for (j, b) in segments.iter().enumerate().skip(i + 1) {
                    if a.path_id == b.path_id {
                        continue;
                    }
                    let dist = segment_distance(
                        pcbcraft_geom::Point::new(a.from[0], a.from[1]),
                        pcbcraft_geom::Point::new(a.to[0], a.to[1]),
                        pcbcraft_geom::Point::new(b.from[0], b.from[1]),
                        pcbcraft_geom::Point::new(b.to[0], b.to[1]),
                    );
                    if dist < minimum - 1e-6 && !reported.contains(&(i, j)) {
                        return Err(format!(
                            "seed {seed}: the grid skipped segments {i} and {j}"
                        ));
                    }
                }
            }
            let found = toolpath_gap_findings(&segments, 0.5, 0.1).len();
            let scan = full_scan_count(&segments, minimum);
            assert_eq!(found, scan.min(50), "seed {seed}");
        }
        Ok(())
    }

    /// If `SegmentGrid` gains a stored neighbour list per segment, this stops compiling.
    fn assert_grid_has_no_stored_neighbour_lists(grid: SegmentGrid) {
        let SegmentGrid {
            cell: _,
            min: _,
            cols: _,
            rows: _,
            cells: _,
            wide: _,
        } = grid;
    }

    #[test]
    fn neighbours_gathered_one_segment_at_a_time_not_all_pairs_in_memory() {
        let segments = dense_isolation_ring_segments(800);
        let margin = 0.6;
        assert_grid_has_no_stored_neighbour_lists(SegmentGrid::new(&segments, margin));
        let grid = SegmentGrid::new(&segments, margin);
        let mut total = 0usize;
        for i in 0..segments.len() {
            total += grid.candidates_for_segment(i, margin, &segments).len();
        }
        let (indexed, count) = toolpath_gap_pair_candidates(&segments, margin);
        assert_eq!(total, indexed);
        assert!(count > 100);
    }

    #[test]
    fn same_path_segment_pairs_are_never_stored() {
        let segments = scatter_toolpaths(11, 120);
        let margin = 0.6;
        let grid = SegmentGrid::new(&segments, margin);
        for i in 0..segments.len() {
            let path_id = segments[i].path_id;
            for j in grid.candidates_for_segment(i, margin, &segments) {
                assert_ne!(
                    segments[j].path_id, path_id,
                    "segment {i} and {j} share path_id {path_id}"
                );
            }
        }
    }

    #[test]
    fn gathering_stops_once_fifty_findings_reached() {
        let mut segments = Vec::new();
        for index in 0..120u32 {
            let y = (index as f64) * 0.08;
            segments.push(seg([0.0, y], [40.0, y], index + 1));
        }
        assert!(segments.len() >= 80);
        let margin = 0.6;
        CANDIDATE_CELL_ENTRY_EXAMINES.store(0, Ordering::SeqCst);
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert_eq!(findings.len(), 50);
        let capped_examines = CANDIDATE_CELL_ENTRY_EXAMINES.load(Ordering::SeqCst);
        CANDIDATE_CELL_ENTRY_EXAMINES.store(0, Ordering::SeqCst);
        let grid = SegmentGrid::new(&segments, margin);
        for i in 0..segments.len() {
            grid.candidates_for_segment(i, margin, &segments);
        }
        let full_examines = CANDIDATE_CELL_ENTRY_EXAMINES.load(Ordering::SeqCst);
        assert!(
            capped_examines * 4 < full_examines,
            "capped findings run examined {capped_examines} cell entries, full gather examined {full_examines}"
        );
    }

    #[test]
    fn more_than_four_thousand_segments_still_finds_a_gap() {
        let mut segments = scatter_toolpaths(99, 5000);
        segments.push(seg([0.0, 0.0], [200.0, 0.0], 100));
        segments.push(seg([0.0, 0.35], [200.0, 0.35], 101));
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        assert!(!findings.is_empty());
        assert!(
            findings
                .iter()
                .all(|f| !f.message.contains("Too many segments")),
            "{findings:?}"
        );
    }

    /// Short segments on a coarse grid, like dense isolation rings on a large board.
    fn dense_isolation_ring_segments(count: usize) -> Vec<ToolpathSegmentRef> {
        let mut segments = Vec::with_capacity(count);
        for id in 0..count as u32 {
            let x = (id % 80) as f64 * 4.0;
            let y = (id / 80) as f64 * 4.0;
            segments.push(seg(
                [x, y],
                [x + 2.5, y + 0.2 * (id % 3) as f64],
                1 + id % 11,
            ));
        }
        segments
    }

    #[test]
    fn spatial_index_on_a_dense_board_does_not_compare_every_pair() {
        let segments = dense_isolation_ring_segments(5000);
        let minimum = 0.6;
        let (asked, count) = toolpath_gap_pair_candidates(&segments, minimum);
        let every_pair = count * (count - 1) / 2;
        assert!(
            asked * 20 < every_pair,
            "the grid asks about {asked} of {every_pair} pairs"
        );
    }

    #[test]
    fn toolpath_gap_findings_on_a_dense_large_board_finishes_within_its_budget()
    -> Result<(), String> {
        const SEGMENTS: usize = 6000;
        const LIMIT_MS: u128 = 15_000;
        let segments = dense_isolation_ring_segments(SEGMENTS);
        assert!(segments.len() > 4000);
        #[expect(
            clippy::disallowed_methods,
            reason = "host-only timing guard for issue 2254"
        )]
        let started = std::time::Instant::now();
        let findings = toolpath_gap_findings(&segments, 0.5, 0.1);
        let elapsed_ms = started.elapsed().as_millis();
        assert!(
            findings.len() < 50,
            "the bench board should stay under the fifty-finding cap, got {}",
            findings.len()
        );
        if elapsed_ms > LIMIT_MS {
            return Err(format!(
                "toolpath_gap_findings on {SEGMENTS} segments took {elapsed_ms} ms, above the {LIMIT_MS} ms gate"
            ));
        }
        Ok(())
    }
}
