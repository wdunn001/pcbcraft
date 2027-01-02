//! Regression checks for issue #3457: footprint handedness test cross-references.

const VIEW_SIDE: &str = include_str!("../../ui-egui/src/e2e/view_side.rs");
const GERBER_HANDEDNESS_PATH: &str = "crates/io-gerber-checks/tests/footprint_handedness.rs";
const IO_HANDEDNESS_PATH: &str = "crates/io/tests/footprint_handedness.rs";

fn doc_before_fn<'a>(src: &'a str, fn_name: &str) -> Result<&'a str, String> {
    let needle = format!("fn {fn_name}(");
    let idx = src
        .find(&needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &src[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

fn line_is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*')
}

#[test]
fn view_side_doc_names_gerber_checks_footprint_handedness_test() -> Result<(), String> {
    let doc = doc_before_fn(
        VIEW_SIDE,
        "footprint_handedness_layout_screen_matches_the_board_camera",
    )?;
    if !doc.contains(GERBER_HANDEDNESS_PATH) {
        return Err(format!(
            "view_side layout screen doc must name {GERBER_HANDEDNESS_PATH}"
        ));
    }
    Ok(())
}

#[test]
fn no_crate_comment_names_io_footprint_handedness_path() -> Result<(), String> {
    scan_crate_sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

fn scan_crate_sources(crates_root: &std::path::Path) -> Result<(), String> {
    let mut stack = vec![crates_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if path.extension().is_some_and(|e| e == "rs") {
                check_rs_file(&path)?;
            }
        }
    }
    Ok(())
}

fn check_rs_file(path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    for (lineno, line) in text.lines().enumerate() {
        if line.contains(IO_HANDEDNESS_PATH) && line_is_comment(line) {
            return Err(format!(
                "{}:{} comment names the old footprint handedness test path",
                path.display(),
                lineno + 1
            ));
        }
    }
    Ok(())
}
