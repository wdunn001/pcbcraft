//! CI guard: Linux packaging ids match `packaging/env.sh` and the desktop app.
use std::path::Path;

pub fn run(root: &Path) -> Result<(), String> {
    let app_id = read_app_id(&root.join("packaging/env.sh"))?;
    let mut problems = Vec::new();
    check_file_contains(
        &root.join("apps/pcbcraft/src/main.rs"),
        &format!("with_app_id(\"{app_id}\")"),
        "Wayland app_id",
        &mut problems,
    );
    check_desktop(root, &app_id, &mut problems);
    check_metainfo(root, &app_id, &mut problems);
    check_mime(root, &app_id, &mut problems);
    check_file_contains(
        &root.join("packaging/linux/AppRun"),
        &format!("DESK_ID={app_id}"),
        "AppImage DESK_ID",
        &mut problems,
    );
    if problems.is_empty() {
        println!("packaging app id check passed ({app_id})");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn read_app_id(env_sh: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(env_sh).map_err(|e| format!("{}: {e}", env_sh.display()))?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("APP_ID=") {
            return Ok(rest.trim().to_string());
        }
    }
    Err(format!("{}: missing APP_ID=", env_sh.display()))
}

fn check_desktop(root: &Path, app_id: &str, problems: &mut Vec<String>) {
    let path = root.join(format!("assets/platforms/linux/{app_id}.desktop"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        problems.push(format!("{}: missing desktop file", path.display()));
        return;
    };
    for key in ["Icon", "StartupWMClass"] {
        let needle = format!("{key}={app_id}");
        if !text.contains(&needle) {
            problems.push(format!("{}: expected `{needle}`", path.display()));
        }
    }
}

fn check_metainfo(root: &Path, app_id: &str, problems: &mut Vec<String>) {
    let path = root.join(format!("assets/platforms/linux/{app_id}.metainfo.xml.in"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        problems.push(format!("{}: missing metainfo template", path.display()));
        return;
    };
    let needle = format!("<id>{app_id}</id>");
    if !text.contains(&needle) {
        problems.push(format!("{}: expected `{needle}`", path.display()));
    }
}

fn check_mime(root: &Path, app_id: &str, problems: &mut Vec<String>) {
    let path = root.join(format!("assets/platforms/linux/{app_id}.mime.xml"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        problems.push(format!("{}: missing MIME file", path.display()));
        return;
    };
    let needle = format!(r#"<icon name="{app_id}""#);
    if !text.contains(&needle) {
        problems.push(format!("{}: expected icon name `{app_id}`", path.display()));
    }
}

fn check_file_contains(path: &Path, needle: &str, label: &str, problems: &mut Vec<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        problems.push(format!("{}: missing {label}", path.display()));
        return;
    };
    if !text.contains(needle) {
        problems.push(format!(
            "{}: {label} must contain `{needle}`",
            path.display()
        ));
    }
}
