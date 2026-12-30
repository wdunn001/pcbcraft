//! `pcbcraft-cli mcp setup` as a person runs it, in a home folder of its own.
use std::path::Path;
use std::process::{Command, Output};

fn setup(home: &Path, flags: &[&str]) -> Result<Output, String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pcbcraft-cli"));
    for name in [
        "CODEX_HOME",
        "ATOMCODE_HOME",
        "APPDIR",
        "FLATPAK_ID",
        "XDG_BIN_HOME",
    ] {
        command.env_remove(name);
    }
    command
        .args(["mcp", "setup"])
        .args(flags)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("APPDATA", home.join("roaming"))
        .env("LOCALAPPDATA", home.join("local"))
        .output()
        .map_err(|e| e.to_string())
}

#[test]
fn setup_adds_the_entry_keeps_the_rest_and_takes_it_out_again() -> Result<(), String> {
    let home = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = home.path().join("config/opencode/opencode.json");
    let read = || std::fs::read_to_string(&file).map_err(|e| e.to_string());
    std::fs::create_dir_all(home.path().join("config/opencode")).map_err(|e| e.to_string())?;
    let mine = "{\n  // mine\n  \"mcp\": {\n    \"other\": {\"command\": [\"o\"]}\n  }\n}\n";
    std::fs::write(&file, mine).map_err(|e| e.to_string())?;

    let dry = setup(home.path(), &["--dry-run"])?;
    assert!(String::from_utf8_lossy(&dry.stdout).contains("OpenCode: would add"));
    assert_eq!(read()?, mine);

    assert!(
        setup(home.path(), &["--client", "opencode"])?
            .status
            .success()
    );
    let text = read()?;
    let cli = Path::new(env!("CARGO_BIN_EXE_pcbcraft-cli")).file_stem();
    let cli = cli.and_then(|n| n.to_str()).ok_or("no name")?;
    assert!(text.contains("// mine") && text.contains("\"other\"") && text.contains(cli));
    assert!(setup(home.path(), &[])?.status.success());
    assert_eq!(read()?, text, "a second run changes nothing");

    assert!(setup(home.path(), &["--remove"])?.status.success());
    assert_eq!(read()?, mine);
    Ok(())
}

#[test]
fn setup_says_what_is_wrong_and_gives_an_entry_to_paste() -> Result<(), String> {
    let home = tempfile::tempdir().map_err(|e| e.to_string())?;
    let none = setup(home.path(), &[])?;
    let said = String::from_utf8_lossy(&none.stdout).into_owned();
    assert!(
        none.status.success() && said.contains("\"mcpServers\""),
        "{said}"
    );

    let file = home.path().join("config/opencode/opencode.json");
    std::fs::create_dir_all(home.path().join("config/opencode")).map_err(|e| e.to_string())?;
    std::fs::write(&file, "{ nope").map_err(|e| e.to_string())?;
    let broken = setup(home.path(), &[])?;
    assert!(!broken.status.success());
    assert!(String::from_utf8_lossy(&broken.stderr).contains("left unchanged"));
    assert!(String::from_utf8_lossy(&broken.stdout).contains("\"mcpServers\""));
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    assert_eq!(text, "{ nope");

    for wrong in [
        &["--client"][..],
        &["--client", "nobody"],
        &["--dryrun"],
        &["--client", "opencode", "opencode"],
        &["--client", "opencode", "--client", "cursor"],
    ] {
        assert!(!setup(home.path(), wrong)?.status.success(), "{wrong:?}");
    }
    Ok(())
}
