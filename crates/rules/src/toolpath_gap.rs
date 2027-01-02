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
    near: Vec<Vec<usize>>,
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
            near: vec![Vec::new(); segments.len()],
        };
        for (index, segment) in segments.iter().enumerate() {
            let (segment_low, segment_high) = segment_span(segment);
            let grown_low = [segment_low[0] - margin, segment_low[1] - margin];
            let grown_high = [segment_high[0] + margin, segment_high[1] + margin];
            grid.insert(index, grown_low, grown_high);
        }
        grid.collect_neighbours();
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

    fn collect_neighbours(&mut self) {
        for bucket in &self.cells {
            for (at, &item) in bucket.iter().enumerate() {
                for &other in &bucket[at + 1..] {
                    if let Some(list) = self.near.get_mut(item) {
                        list.push(other);
                    }
                    if let Some(list) = self.near.get_mut(other) {
                        list.push(item);
                    }
                }
            }
        }
        let wide = self.wide.clone();
        for &item in &wide {
            for other in 0..self.near.len() {
                if other == item {
                    continue;
                }
                if let Some(list) = self.near.get_mut(item) {
                    list.push(other);
                }
                if let Some(list) = self.near.get_mut(other) {
                    list.push(item);
                }
            }
        }
        for list in &mut self.near {
            list.sort_unstable();
            list.dedup();
        }
    }

    fn pair_count(&self) -> usize {
        self.near
            .iter()
            .enumerate()
            .map(|(item, list)| list.iter().filter(|other| **other > item).count())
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
    (grid.pair_count(), segments.len())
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
    gap_findings_and_compared_pairs(segments, tool_diameter_mm, clearance_mm).0
}

/// The findings of [`toolpath_gap_findings`] and how many segment pairs it measured.
///
/// The count lets a test notice a return to comparing every pair without reading a clock.
fn gap_findings_and_compared_pairs(
    segments: &[ToolpathSegmentRef],
    tool_diameter_mm: f64,
    clearance_mm: f64,
) -> (Vec<Finding>, usize) {
    let minimum = tool_diameter_mm + clearance_mm;
    let margin = if minimum.is_finite() {
        minimum.max(0.0)
    } else {
        0.0
    };
    let grid = SegmentGrid::new(segments, margin);
    let mut result = vec![];
    let mut compared = 0;

    for (i, a) in segments.iter().enumerate() {
        for &j in &grid.near[i] {
            if j <= i {
                continue;
            }
            let b = &segments[j];
            if a.path_id == b.path_id {
                continue;
            }
            compared += 1;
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
                    return (result, compared);
                }
            }
        }
    }

    (result, compared)
}

#[cfg(test)]
mod tests {
    use super::*;

    type TimingBoardKnownGap = ([f64; 2], [f64; 2], u32, [f64; 2], [f64; 2], u32, [f64; 2]);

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
        for seed in 1..=32 {
            let segments = scatter_toolpaths(seed, 200);
            let minimum = 0.6;
            let grid = SegmentGrid::new(&segments, minimum);
            let mut reported = std::collections::BTreeSet::new();
            for (i, list) in grid.near.iter().enumerate() {
                for &j in list {
                    reported.insert((i.min(j), i.max(j)));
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

    /// Dense ring count for the timing board; deliberate gaps sit in this layout.
    const TIMING_BOARD_DENSE_SEGMENTS: usize = 6000;

    /// Extra segments beside the dense layout so pairwise work grows without new gaps.
    ///
    /// The whole board then has 100,006 segments, which is about 5 billion pairs.
    const TIMING_BOARD_FILLER_SEGMENTS: usize = 94_000;

    /// Wall clock budget of the indexed check; an overrun is noted, never asserted.
    ///
    /// A full scan would have to measure a pair every 0.6 ns to fit, which is about three
    /// clock cycles at 5 GHz. One `segment_distance` call between separate segments does four
    /// divisions and four point distances, so it cannot.
    const TIMING_BOARD_WALL_CLOCK: std::time::Duration = std::time::Duration::from_secs(3);

    /// Deliberate sub-minimum gaps used by the dense-board timing test.
    ///
    /// Each entry is two segments on different `path_id`s and the finding centre
    /// the check should report (same formula as `toolpath_gap_findings`).
    const TIMING_BOARD_KNOWN_GAPS: [TimingBoardKnownGap; 3] = [
        (
            [10.0, 5.0],
            [40.0, 5.0],
            200,
            [10.0, 5.35],
            [40.0, 5.35],
            201,
            [25.0, 5.175],
        ),
        (
            [120.0, 20.0],
            [150.0, 20.0],
            202,
            [120.0, 20.35],
            [150.0, 20.35],
            203,
            [135.0, 20.175],
        ),
        (
            [60.0, 41.0],
            [110.0, 41.0],
            204,
            [60.0, 41.35],
            [110.0, 41.35],
            205,
            [85.0, 41.175],
        ),
    ];

    /// Segments above the dense ring so brute-force pair work grows without new gaps.
    ///
    /// They sit at least 2 mm apart, and the 300 columns keep the board inside the grid's
    /// size limit. Past that limit distant rows would share cells and slow the indexed check.
    fn timing_board_filler_segments(first_path_id: u32, count: usize) -> Vec<ToolpathSegmentRef> {
        let mut segments = Vec::with_capacity(count);
        for index in 0..count {
            let x = (index % 300) as f64 * 4.0;
            let y = 400.0 + (index / 300) as f64 * 4.0;
            segments.push(seg([x, y], [x + 2.0, y], first_path_id + index as u32));
        }
        segments
    }

    fn timing_board_segments() -> Vec<ToolpathSegmentRef> {
        let mut segments = dense_isolation_ring_segments(TIMING_BOARD_DENSE_SEGMENTS);
        segments.extend(timing_board_filler_segments(
            300,
            TIMING_BOARD_FILLER_SEGMENTS,
        ));
        for &(from_a, to_a, id_a, from_b, to_b, id_b, _) in &TIMING_BOARD_KNOWN_GAPS {
            segments.push(seg(from_a, to_a, id_a));
            segments.push(seg(from_b, to_b, id_b));
        }
        segments
    }

    fn finding_covers_gap(findings: &[Finding], centre: [f64; 2]) -> bool {
        const TOL_MM: f64 = 0.02;
        findings.iter().any(|finding| {
            finding.code == "toolpath_gap"
                && finding.markers.place_mm.is_some_and(|place| {
                    (place[0] - centre[0]).abs() < TOL_MM && (place[1] - centre[1]).abs() < TOL_MM
                })
        })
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
        let segments = timing_board_segments();
        assert!(segments.len() > 4000);
        #[expect(
            clippy::disallowed_methods,
            reason = "host-only timing guard for issue 2254"
        )]
        let started = std::time::Instant::now();
        let (findings, compared) = gap_findings_and_compared_pairs(&segments, 0.5, 0.1);
        pcbcraft_clock::time_limit(
            "the dense board gap findings",
            started.elapsed(),
            TIMING_BOARD_WALL_CLOCK,
        );
        let every_pair = segments.len() * (segments.len() - 1) / 2;
        assert!(
            compared * 20 < every_pair,
            "the check measured {compared} of {every_pair} pairs, so it no longer skips distant ones"
        );
        assert!(
            findings.len() >= TIMING_BOARD_KNOWN_GAPS.len(),
            "expected at least one finding per known gap, got {:?}",
            findings
        );
        assert!(
            findings
                .iter()
                .all(|finding| finding.code == "toolpath_gap"
                    && !finding.message.contains("Too many")),
            "findings must be real gaps, not refusal rows: {:?}",
            findings
        );
        for &(_, _, _, _, _, _, centre) in &TIMING_BOARD_KNOWN_GAPS {
            assert!(
                finding_covers_gap(&findings, centre),
                "missing documented gap near {:.2}, {:.2} mm in {:?}",
                centre[0],
                centre[1],
                findings
            );
        }
        assert!(
            findings.len() < 50,
            "the bench board should stay under the fifty-finding cap, got {}",
            findings.len()
        );
        Ok(())
    }
}
