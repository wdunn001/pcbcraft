//! Back-drill in the fabrication files (issue #645): its own Excellon file
//! per pass, and no change for a project without one.

mod common;
use common::*;
use pcbcraft_io::{PACKAGE_CREATION_DATE, gerber_files_at};

#[test]
fn a_backdrill_pass_gets_its_own_drill_file() -> T {
    let files = pcbcraft_io::gerber_files(&backdrill_board()?)?;
    let bottom = files
        .get("pcb-BackDrill-L6-L5.drl")
        .ok_or("no file for the pass from the bottom")?;
    let top = files
        .get("pcb-BackDrill-L1-L2.drl")
        .ok_or("no file for the pass from the top")?;
    golden("backdrill_from_bottom.drl", bottom)?;
    golden("backdrill_from_top.drl", top)?;
    assert_eq!(
        files.keys().filter(|k| k.contains("BackDrill")).count(),
        2,
        "one file per pass"
    );
    let plated = files.get("pcb-Plated.drl").ok_or("no plated file")?;
    assert!(
        !plated.contains("C0.500") && !plated.contains("C0.600"),
        "the through file keeps only the via drills: {plated}"
    );
    Ok(())
}

/// Copper file names of the back-drill board, top first, each with the via
/// flashes its back-drills remove when every inner pad is kept: the pass from
/// the top takes the via at x 14, the pass from the bottom those at x 10 and 12.
const COPPER_FILES: [(&str, &[&str]); 6] = [
    ("pcb-F.Cu.gbr", &["X14000000Y10000000D03*"]),
    ("pcb-L2.gbr", &["X14000000Y10000000D03*"]),
    ("pcb-L3.gbr", &[]),
    ("pcb-L4.gbr", &[]),
    (
        "pcb-L5.gbr",
        &["X10000000Y10000000D03*", "X12000000Y10000000D03*"],
    ),
    (
        "pcb-B.Cu.gbr",
        &["X10000000Y10000000D03*", "X12000000Y10000000D03*"],
    ),
];

/// The lines of a copper file without its digest, which follows the content.
fn copper_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.starts_with("%TF.MD5,"))
        .collect()
}

#[test]
fn a_project_without_backdrills_exports_the_same_files_as_before() -> T {
    // One pinned date, so two exports differ only by what the board changes.
    let stamp = "2024-06-01T12:00:00Z";
    for pad_removal in [false, true] {
        let mut with = backdrill_board()?;
        with.board.rules = Some(pcbcraft_doc::FabRules {
            remove_unused_inner_pads: Some(pad_removal),
            ..Default::default()
        });
        let mut without = with.clone();
        for v in &mut without.board.vias {
            v.backdrill = None;
        }
        let a = pcbcraft_io::gerber_files_at(&with, stamp)?;
        let b = pcbcraft_io::gerber_files_at(&without, stamp)?;
        for (name, text) in &b {
            if [
                "README-fabrication.txt",
                "pcb-DrillMap.gbr",
                "pcb-job.gbrjob",
            ]
            .contains(&name.as_str())
                || COPPER_FILES.iter().any(|(copper, _)| copper == name)
            {
                continue;
            }
            assert_eq!(
                a.get(name),
                Some(text),
                "{name} must not change (pad removal {pad_removal})"
            );
        }
        for (name, drilled) in COPPER_FILES {
            let drilled_copper = a.get(name).ok_or_else(|| format!("no file {name}"))?;
            let plain_copper = b.get(name).ok_or_else(|| format!("no file {name}"))?;
            // No via is connected on an inner layer, so pad removal has
            // already taken those lands off both boards.
            let outer = name == "pcb-F.Cu.gbr" || name == "pcb-B.Cu.gbr";
            let removed: &[&str] = if pad_removal && !outer { &[] } else { drilled };
            let mut expected = copper_lines(plain_copper);
            for flash in removed {
                assert!(
                    expected.contains(flash),
                    "{name} flashes {flash} without a back-drill (pad removal {pad_removal})"
                );
            }
            expected.retain(|line| !removed.contains(line));
            assert_eq!(
                copper_lines(drilled_copper),
                expected,
                "{name} may only lose the back-drilled via lands (pad removal {pad_removal})"
            );
        }
        assert!(!b.keys().any(|k| k.contains("BackDrill")));
    }
    Ok(())
}
