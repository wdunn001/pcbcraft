//! Tests of the assistant setup, ported with it from SolidCraft. Every home folder is a fixture.
use super::*;
use std::error::Error;
use std::fs;

type Done = Result<(), Box<dyn Error>>;

const EXE: &str = "/opt/pcbcraft/pcbcraft-cli";

/// A home folder of its own; the config folder is `xdg` inside it.
struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new(folders: &[&str]) -> Result<Self, Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        for folder in folders {
            fs::create_dir_all(dir.path().join(folder))?;
        }
        Ok(Self { dir })
    }
    fn path(&self, file: &str) -> PathBuf {
        self.dir.path().join(file)
    }
    fn homes(&self) -> ClientHomes {
        ClientHomes {
            home: Some(self.dir.path().to_owned()),
            xdg_config: Some(self.path("xdg")),
            ..ClientHomes::default()
        }
    }
    fn setup(&self, exe: &str) -> Result<AgentSetup, SetupError> {
        AgentSetup::new(self.homes(), Path::new(exe))
    }
    fn read(&self, file: &str) -> Result<String, Box<dyn Error>> {
        Ok(fs::read_to_string(self.path(file))?)
    }
    fn json(&self, file: &str) -> Result<Value, Box<dyn Error>> {
        Ok(serde_json::from_str(&self.read(file)?)?)
    }
    fn write(&self, file: &str, text: &str) -> Done {
        Ok(fs::write(self.path(file), text)?)
    }
}

fn client(setup: &AgentSetup, id: &str) -> Result<Client, String> {
    let found = setup.clients().into_iter().find(|c| c.id == id);
    found.ok_or_else(|| format!("{id} was not found"))
}

fn apply(setup: &AgentSetup, id: &str, action: Action) -> Result<Change, Box<dyn Error>> {
    Ok(setup.apply(&client(setup, id)?, action, false)?)
}

fn edit(text: &str, shape: Shape) -> Result<(String, Change), String> {
    let mut t = text.to_owned();
    let change = edit_json(&mut t, shape, EXE, Action::Connect)?;
    Ok((t, change))
}

const OPENCODE: &str = "xdg/opencode/opencode.json";
const MINE: &str = "{\n  // my own notes\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"other\": {\"type\": \"local\", \"command\": [\"o\"]}, /* keep */\n  },\n}\n";

#[test]
fn opencode_gets_one_entry_and_everything_else_stays() -> Done {
    let home = Home::new(&["xdg/opencode"])?;
    home.write(OPENCODE, MINE)?;
    let setup = home.setup(EXE)?;
    let found = client(&setup, "opencode")?;
    assert_eq!(
        (found.label, &found.state),
        ("OpenCode", &State::NotConnected)
    );
    assert_eq!(setup.apply(&found, Action::Connect, true)?, Change::Added);
    assert_eq!(home.read(OPENCODE)?, MINE, "a dry run writes nothing");

    assert_eq!(setup.apply(&found, Action::Connect, false)?, Change::Added);
    let text = home.read(OPENCODE)?;
    for kept in [
        "// my own notes",
        "\"theme\": \"dark\"",
        "[\"o\"]}",
        "/* keep */",
    ] {
        assert!(text.contains(kept), "{kept} is gone from {text}");
    }
    let list = root_object(&text)?;
    let at = list
        .members
        .iter()
        .find(|m| m.key == "mcp")
        .ok_or("no mcp")?;
    let servers = scan_object(text.as_bytes(), at.val.0, 0)?;
    let ours = servers
        .members
        .iter()
        .find(|m| m.key == NAME)
        .ok_or("no entry")?;
    let entry: Value = serde_json::from_str(text.get(ours.val.0..ours.val.1).unwrap_or_default())?;
    assert_eq!(
        entry,
        json!({"type": "local", "command": [EXE, "mcp"], "enabled": true})
    );
    assert_eq!(home.read("xdg/opencode/opencode.json.bak")?, MINE);

    assert_eq!(client(&setup, "opencode")?.state, State::Connected);
    assert_eq!(
        apply(&setup, "opencode", Action::Connect)?,
        Change::Unchanged
    );
    assert_eq!(home.read(OPENCODE)?, text, "a second run changes nothing");

    assert_eq!(
        apply(&setup, "opencode", Action::Disconnect)?,
        Change::Removed
    );
    let after = home.read(OPENCODE)?;
    assert!(
        !after.contains(NAME) && after.contains("[\"o\"]}"),
        "{after}"
    );
    assert_eq!(
        apply(&setup, "opencode", Action::Disconnect)?,
        Change::Absent
    );
    Ok(())
}

#[test]
fn opencode_keeps_to_the_jsonc_file_the_user_has() -> Done {
    let home = Home::new(&["xdg/opencode"])?;
    home.write("xdg/opencode/opencode.jsonc", "{}\n")?;
    let setup = home.setup(EXE)?;
    apply(&setup, "opencode", Action::Connect)?;
    assert!(home.read("xdg/opencode/opencode.jsonc")?.contains(EXE));
    assert!(!home.path(OPENCODE).exists());
    Ok(())
}

#[test]
fn a_missing_file_is_made_and_a_client_that_is_not_installed_is_not() -> Done {
    let home = Home::new(&["xdg/opencode"])?;
    let setup = home.setup(EXE)?;
    let ids: Vec<&str> = setup.clients().iter().map(|c| c.id).collect();
    assert_eq!(ids, ["opencode"]);
    assert!(!home.path(OPENCODE).exists(), "looking writes nothing");
    apply(&setup, "opencode", Action::Connect)?;
    assert_eq!(
        home.json(OPENCODE)?["mcp"][NAME]["command"],
        json!([EXE, "mcp"])
    );
    assert!(!home.path("xdg/opencode/opencode.json.bak").exists());
    Ok(())
}

/// Each client's own file and form, from an empty configuration folder.
fn fresh(folder: &str, id: &str, file: &str, pointer: &str, want: &Value) -> Done {
    let home = Home::new(&[folder])?;
    let setup = home.setup(EXE)?;
    assert_eq!(apply(&setup, id, Action::Connect)?, Change::Added, "{id}");
    let value = home.json(file)?;
    assert_eq!(value.pointer(pointer), Some(want), "{id}: {value}");
    assert_eq!(client(&setup, id)?.state, State::Connected, "{id}");
    assert_eq!(
        apply(&setup, id, Action::Disconnect)?,
        Change::Removed,
        "{id}"
    );
    assert_eq!(home.json(file)?.pointer(pointer), None, "{id}");
    Ok(())
}

#[test]
fn claude_code_is_set_up() -> Done {
    let want = json!({"type": "stdio", "command": EXE, "args": ["mcp"]});
    fresh(
        ".claude",
        "claude-code",
        ".claude.json",
        "/mcpServers/pcbcraft",
        &want,
    )
}

#[test]
fn claude_desktop_is_set_up() -> Done {
    let folder = if cfg!(target_os = "macos") {
        "Library/Application Support/Claude"
    } else {
        "xdg/Claude"
    };
    if cfg!(windows) {
        return Ok(());
    }
    let file = format!("{folder}/claude_desktop_config.json");
    let want = json!({"command": EXE, "args": ["mcp"]});
    fresh(
        folder,
        "claude-desktop",
        &file,
        "/mcpServers/pcbcraft",
        &want,
    )
}

#[test]
fn claude_desktop_from_the_windows_store_is_found_in_both_places() -> Done {
    let home = Home::new(&[
        "roaming/Claude",
        "local/Packages/Claude_x1/LocalCache/Roaming/Claude",
        "local/Claude-Data/claude_x1",
    ])?;
    let homes = ClientHomes {
        appdata: Some(home.path("roaming")),
        local_appdata: Some(home.path("local")),
        ..ClientHomes::default()
    };
    let setup = AgentSetup::new(homes, Path::new(EXE))?;
    let desktop = setup
        .clients()
        .iter()
        .filter(|c| c.id == "claude-desktop")
        .count();
    assert_eq!(desktop, 3);
    Ok(())
}

#[test]
fn cursor_is_set_up() -> Done {
    let want = json!({"command": EXE, "args": ["mcp"]});
    fresh(
        ".cursor",
        "cursor",
        ".cursor/mcp.json",
        "/mcpServers/pcbcraft",
        &want,
    )
}

#[test]
fn vs_code_is_set_up() -> Done {
    let folder = if cfg!(target_os = "macos") {
        "Library/Application Support/Code/User"
    } else {
        "xdg/Code/User"
    };
    if cfg!(windows) {
        return Ok(());
    }
    let want = json!({"type": "stdio", "command": EXE, "args": ["mcp"]});
    fresh(
        folder,
        "vscode",
        &format!("{folder}/mcp.json"),
        "/servers/pcbcraft",
        &want,
    )
}

#[test]
fn codex_is_set_up_and_keeps_its_comments_and_tables() -> Done {
    let home = Home::new(&[".codex"])?;
    let mine = "# my codex\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"o\" # mine\n";
    home.write(".codex/config.toml", mine)?;
    let setup = home.setup(EXE)?;
    assert_eq!(apply(&setup, "codex", Action::Connect)?, Change::Added);
    let text = home.read(".codex/config.toml")?;
    assert!(text.starts_with(mine), "{text}");
    assert!(text.contains("[mcp_servers.pcbcraft]"), "{text}");
    assert_eq!(apply(&setup, "codex", Action::Connect)?, Change::Unchanged);
    // Another copy of the CLI, with a setting of the user's.
    let old = "[mcp_servers.pcbcraft]\ncommand = \"/old/pcbcraft-cli\"\nargs = [\"mcp\"]\nstartup_timeout_sec = 30\n";
    home.write(".codex/config.toml", old)?;
    assert_eq!(client(&setup, "codex")?.state, State::Outdated);
    assert_eq!(apply(&setup, "codex", Action::Connect)?, Change::Updated);
    let text = home.read(".codex/config.toml")?;
    assert!(
        text.contains("startup_timeout_sec = 30") && text.contains(EXE),
        "{text}"
    );
    // An entry with an argument of the user's.
    let custom =
        "[mcp_servers.pcbcraft]\ncommand = \"/x/pcbcraft-cli\"\nargs = [\"mcp\", \"--headless\"]\n";
    home.write(".codex/config.toml", custom)?;
    for action in [Action::Connect, Action::Disconnect] {
        assert_eq!(apply(&setup, "codex", action)?, Change::Custom);
    }
    assert_eq!(home.read(".codex/config.toml")?, custom);
    home.write(".codex/config.toml", &format!("{mine}\n{old}"))?;
    assert_eq!(apply(&setup, "codex", Action::Disconnect)?, Change::Removed);
    let text = home.read(".codex/config.toml")?;
    assert!(
        text.contains("[mcp_servers.other]") && !text.contains(NAME),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_other_clients_are_set_up_in_their_own_forms() -> Done {
    let plain = json!({"command": EXE, "args": ["mcp"]});
    let copilot = json!({"type": "local", "command": EXE, "args": ["mcp"], "tools": ["*"]});
    let stdio = json!({"type": "stdio", "command": EXE, "args": ["mcp"]});
    let list = "/mcpServers/pcbcraft";
    fresh(".gemini", "gemini", ".gemini/settings.json", list, &plain)?;
    fresh(
        ".copilot",
        "copilot",
        ".copilot/mcp-config.json",
        list,
        &copilot,
    )?;
    let windsurf = ".codeium/windsurf";
    fresh(
        windsurf,
        "windsurf",
        ".codeium/windsurf/mcp_config.json",
        list,
        &plain,
    )?;
    fresh("xdg/muse", "muse", "xdg/muse/settings.json", list, &stdio)?;
    fresh(".atomcode", "atomcode", ".atomcode/mcp.json", list, &plain)?;
    if !cfg!(windows) {
        let file = "xdg/zed/settings.json";
        fresh("xdg/zed", "zed", file, "/context_servers/pcbcraft", &plain)?;
    }
    Ok(())
}

#[test]
fn every_client_setup_can_find_has_a_name_people_know() -> Done {
    let home = Home::new(&[
        "xdg/opencode",
        "xdg/Claude",
        "xdg/zed",
        "xdg/Code/User",
        "xdg/muse",
        ".claude",
        ".cursor",
        ".codex",
        ".gemini",
        ".copilot",
        ".codeium/windsurf",
        ".atomcode",
    ])?;
    for found in home.setup(EXE)?.clients() {
        assert!(CLIENTS.contains(&(found.id, found.label)), "{found:?}");
    }
    Ok(())
}

#[test]
fn an_old_path_is_updated_and_the_users_own_entry_is_not() -> Done {
    let old = r#"{"mcpServers": {"pcbcraft": {"command": "C:\\Old\\pcbcraft-cli.exe", "args": ["mcp"], "env": {"A": "1"}}}}"#;
    let (t, change) = edit(old, Shape::McpServers)?;
    assert_eq!(change, Change::Updated);
    let v: Value = serde_json::from_str(&t)?;
    assert_eq!(v["mcpServers"][NAME]["command"], EXE);
    assert_eq!(
        v["mcpServers"][NAME]["env"],
        json!({"A": "1"}),
        "other fields stay"
    );
    for custom in [
        r#"{"mcpServers": {"pcbcraft": {"command": "/x/pcbcraft-cli", "args": ["mcp", "--sample"]}}}"#,
        r#"{"mcpServers": {"pcbcraft": {"command": "node", "args": ["mcp"]}}}"#,
        r#"{"mcpServers": {"pcbcraft": {"command": "/x/pcbcraft-cli", /* mine */ "args": ["mcp"]}}}"#,
        r#"{"mcpServers": {"pcbcraft": {"url": "http://localhost"}}}"#,
    ] {
        assert_eq!(
            edit(custom, Shape::McpServers)?,
            (custom.to_owned(), Change::Custom)
        );
    }
    // The app itself, which opens a window instead of answering: corrected.
    let app = r#"{"mcpServers": {"pcbcraft": {"command": "/usr/bin/pcbcraft", "args": ["mcp"]}}}"#;
    assert_eq!(edit(app, Shape::McpServers)?.1, Change::Updated);
    let off = r#"{"mcp": {"pcbcraft": {"type": "local", "command": ["/old/pcbcraft-cli", "mcp"], "enabled": false}}}"#;
    let v: Value = serde_json::from_str(&edit(off, Shape::OpenCode)?.0)?;
    assert_eq!(
        v["mcp"][NAME],
        json!({"type": "local", "command": [EXE, "mcp"], "enabled": false})
    );
    Ok(())
}

#[test]
fn a_file_that_does_not_parse_is_reported_and_not_changed() -> Done {
    let home = Home::new(&["xdg/opencode", ".codex"])?;
    let setup = home.setup(EXE)?;
    for bad in [
        "[1]",
        "{\"a\": ",
        "{\"a\": 1} x",
        "{\"mcp\": 3}",
        "{ nope",
        "{\"mcp\": {}, \"theme\": tru}",
        "{\"mcp\": {} \"theme\": 1}",
        "{\"mcp\": {},, \"theme\": 1}",
        "{\"mcp\": {}, \"list\": [1 2]}",
        "/*",
    ] {
        home.write(OPENCODE, bad)?;
        let found = client(&setup, "opencode")?;
        assert!(
            matches!(found.state, State::Unreadable(_)),
            "{bad}: {found:?}"
        );
        for action in [Action::Connect, Action::Disconnect] {
            assert!(setup.apply(&found, action, false).is_err(), "{bad}");
        }
        assert_eq!(home.read(OPENCODE)?, bad);
    }
    home.write(".codex/config.toml", "a = [")?;
    assert!(apply(&setup, "codex", Action::Connect).is_err());
    assert_eq!(home.read(".codex/config.toml")?, "a = [");
    Ok(())
}

const CURSOR_SETTINGS: &str = ".cursor/mcp.json";

/// Cursor's settings path is a directory so a read fails for a reason other than not found.
fn cursor_with_unreadable_settings() -> Result<(Home, AgentSetup, Client), Box<dyn Error>> {
    let home = Home::new(&[".cursor"])?;
    fs::create_dir_all(home.path(CURSOR_SETTINGS))?;
    let setup = home.setup(EXE)?;
    let found = client(&setup, "cursor")?;
    Ok((home, setup, found))
}

#[test]
fn unreadable_settings_path_yields_unreadable_state() -> Done {
    let (_home, _setup, found) = cursor_with_unreadable_settings()?;
    assert!(matches!(found.state, State::Unreadable(_)), "{found:?}");
    Ok(())
}

#[test]
fn unreadable_settings_connect_returns_error() -> Done {
    let (_home, setup, found) = cursor_with_unreadable_settings()?;
    assert!(setup.apply(&found, Action::Connect, false).is_err());
    Ok(())
}

#[test]
fn unreadable_settings_disconnect_returns_error() -> Done {
    let (_home, setup, found) = cursor_with_unreadable_settings()?;
    assert!(setup.apply(&found, Action::Disconnect, false).is_err());
    Ok(())
}

#[test]
fn unreadable_settings_leaves_file_and_skips_backup() -> Done {
    let (home, setup, found) = cursor_with_unreadable_settings()?;
    assert!(home.path(CURSOR_SETTINGS).is_dir());
    for action in [Action::Connect, Action::Disconnect] {
        assert!(setup.apply(&found, action, false).is_err());
    }
    assert!(home.path(CURSOR_SETTINGS).is_dir());
    assert!(!home.path(".cursor/mcp.json.bak").exists());
    Ok(())
}

#[test]
fn an_atomcode_file_never_gets_a_second_server_list() -> Done {
    for list in ["servers", "mcpServers"] {
        let src = format!(
            "{{\n  // mine\n  \"{list}\": {{\n    \"other\": {{\"command\": \"o\"}}\n  }}\n}}\n"
        );
        let (mut t, change) = edit(&src, Shape::AtomCode)?;
        assert_eq!(change, Change::Added, "{list}");
        let v: Value = serde_json::from_str(&t.replace("// mine", ""))?;
        assert_eq!(
            v,
            json!({list: {"other": {"command": "o"}, "pcbcraft": {"command": EXE, "args": ["mcp"]}}})
        );
        assert_eq!(
            edit_json(&mut t, Shape::AtomCode, EXE, Action::Disconnect)?,
            Change::Removed
        );
        assert_eq!(t, src, "removing gives back the file as it was");
    }
    Ok(())
}

#[test]
fn a_new_muse_file_has_the_version_it_needs() -> Done {
    let v: Value = serde_json::from_str(&edit("", Shape::Muse)?.0)?;
    assert_eq!(v["schema_version"], 1);
    let (t, _) = edit(
        "{\n  \"schema_version\": 1,\n  \"model\": \"x\"\n}\n",
        Shape::Muse,
    )?;
    let v: Value = serde_json::from_str(&t)?;
    assert_eq!(
        (&v["schema_version"], &v["model"]),
        (&json!(1), &json!("x"))
    );
    Ok(())
}

#[test]
fn an_appimage_is_registered_as_the_launcher_that_outlives_its_mount() -> Done {
    let home = Home::new(&["mount/usr/bin", "bin", "xdg/opencode"])?;
    home.write("mount/usr/bin/pcbcraft-cli", "")?;
    let inside = home.path("mount/usr/bin/pcbcraft-cli");
    let homes = ClientHomes {
        appdir: Some(home.path("mount")),
        bin: Some(home.path("bin")),
        ..home.homes()
    };
    let setup = |cli: &Path| AgentSetup::new(homes.clone(), cli);
    assert!(matches!(setup(&inside), Err(SetupError::NoLastingCli(_))));
    home.write("bin/pcbcraft-cli", "#!/bin/sh\necho mine\n")?;
    assert!(
        setup(&inside).is_err(),
        "a file the user put there is not ours"
    );
    home.write(
        "bin/pcbcraft-cli",
        &format!("#!/bin/sh\n{APPIMAGE_WRAPPER_MARKER}\n"),
    )?;
    apply(&setup(&inside)?, "opencode", Action::Connect)?;
    let launcher = plain_path(&home.path("bin/pcbcraft-cli"));
    assert_eq!(
        home.json(OPENCODE)?["mcp"][NAME]["command"],
        json!([launcher, "mcp"])
    );
    assert_eq!(
        setup(Path::new(EXE))?.command,
        EXE,
        "a CLI outside the mount stays"
    );
    let app_run = include_str!("../../../packaging/linux/AppRun");
    assert!(app_run.contains(&format!("CLI_MARKER=\"{APPIMAGE_WRAPPER_MARKER}\"")));
    Ok(())
}

#[test]
fn a_flatpak_is_registered_with_the_command_that_starts_it_from_outside() -> Done {
    let home = Home::new(&["xdg/opencode", ".codex", ".cursor"])?;
    let homes = ClientHomes {
        flatpak: true,
        ..home.homes()
    };
    let inside = Path::new("/app/bin/pcbcraft-cli");
    let flatpak = AgentSetup::new(homes.clone(), inside)?;
    let run = [
        "run",
        "--command=pcbcraft-cli",
        "io.github.tangency_labs.pcbcraft",
        "mcp",
    ];
    // An entry with the sandbox's own path is corrected.
    home.write(
        ".cursor/mcp.json",
        r#"{"mcpServers": {"pcbcraft": {"command": "/app/bin/pcbcraft-cli", "args": ["mcp"]}}}"#,
    )?;
    assert_eq!(apply(&flatpak, "cursor", Action::Connect)?, Change::Updated);
    let want = json!({"command": "flatpak", "args": run});
    assert_eq!(home.json(".cursor/mcp.json")?["mcpServers"][NAME], want);
    assert_eq!(client(&flatpak, "cursor")?.state, State::Connected);
    apply(&flatpak, "opencode", Action::Connect)?;
    let whole = [&["flatpak"][..], &run[..]].concat();
    assert_eq!(home.json(OPENCODE)?["mcp"][NAME]["command"], json!(whole));
    // Another install takes it over and back; comments in the arguments stay.
    let native = home.setup(EXE)?;
    let codex = format!(
        "[mcp_servers.pcbcraft]\ncommand = \"{EXE}\"\nargs = [\n  # keep\n  \"mcp\", # this too\n]\n"
    );
    home.write(".codex/config.toml", &codex)?;
    assert_eq!(apply(&flatpak, "codex", Action::Connect)?, Change::Updated);
    assert!(
        home.read(".codex/config.toml")?
            .contains("--command=pcbcraft-cli")
    );
    assert_eq!(apply(&native, "codex", Action::Connect)?, Change::Updated);
    assert_eq!(home.read(".codex/config.toml")?, codex);
    let pasted: Value = serde_json::from_str(&flatpak.snippet())?;
    assert_eq!(pasted, json!({"mcpServers": {"pcbcraft": want}}));
    // Outside a sandbox the same path is only a path.
    assert_eq!(
        home.setup("/app/bin/pcbcraft-cli")?.command,
        "/app/bin/pcbcraft-cli"
    );
    Ok(())
}

fn appimage_inside_without_launcher() -> Result<(Home, PathBuf), Box<dyn Error>> {
    let home = Home::new(&["mount/usr/bin", "bin", "xdg/opencode"])?;
    home.write("mount/usr/bin/pcbcraft-cli", "")?;
    let inside = home.path("mount/usr/bin/pcbcraft-cli");
    Ok((home, inside))
}

fn no_lasting_cli_text(home: &Home, inside: &Path) -> Result<String, Box<dyn Error>> {
    let homes = ClientHomes {
        appdir: Some(home.path("mount")),
        bin: Some(home.path("bin")),
        ..home.homes()
    };
    match AgentSetup::new(homes, inside) {
        Err(SetupError::NoLastingCli(message)) => Ok(message),
        Ok(_) => Err("expected NoLastingCli".into()),
        Err(other) => Err(format!("unexpected setup error: {other}").into()),
    }
}

const MCP_MD: &str = include_str!("../../../docs/mcp.md");

#[test]
fn no_lasting_cli_message_explains_desktop_integration_off() -> Done {
    let (home, inside) = appimage_inside_without_launcher()?;
    let text = no_lasting_cli_text(&home, &inside)?;
    assert!(text.contains("PCBCRAFT_NO_DESKTOP_INTEGRATION"));
    assert!(text.contains("no-desktop-integration"));
    Ok(())
}

#[test]
fn no_lasting_cli_message_explains_launcher_path_blocked() -> Done {
    let (home, inside) = appimage_inside_without_launcher()?;
    home.write("bin/pcbcraft-cli", "#!/bin/sh\necho mine\n")?;
    let text = no_lasting_cli_text(&home, &inside)?;
    assert!(text.contains("rename or remove"));
    assert!(text.contains("~/.local/bin/pcbcraft-cli"));
    Ok(())
}

#[test]
fn no_lasting_cli_message_never_suggests_appimage_mount_path() -> Done {
    let (home, inside) = appimage_inside_without_launcher()?;
    let text = no_lasting_cli_text(&home, &inside)?;
    let mount_path = inside.to_string_lossy();
    assert!(
        !text.contains(mount_path.as_ref()),
        "message must not name the path inside the mount: {text}"
    );
    Ok(())
}

#[test]
fn docs_mcp_md_covers_appimage_without_pcbcraft_cli_launcher() -> Done {
    assert!(MCP_MD.contains("AppImage without the launcher"));
    assert!(MCP_MD.contains("PCBCRAFT_NO_DESKTOP_INTEGRATION"));
    assert!(MCP_MD.contains("~/.local/bin/pcbcraft-cli"));
    Ok(())
}
