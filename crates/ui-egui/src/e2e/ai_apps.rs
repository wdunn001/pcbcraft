//! Stories for connecting AI assistants. The assistants live in a fixture home folder.
use super::super::*;
use super::support::*;
use pcbcraft_engine::user_config::ClientHomes;
use std::path::{Path, PathBuf};

const OPENCODE: &str = "xdg/opencode/opencode.json";

struct Desk {
    app: App,
    ctx: egui::Context,
    home: PathBuf,
}

impl Desk {
    /// A window on a computer where OpenCode is installed with a server of the person's own.
    fn new(name: &str, at_start: bool, preferences: Preferences) -> Result<Self, String> {
        let (config, home) = private_config(name)?;
        let cli = home.join("pcbcraft-cli");
        let folder = home.join("xdg/opencode");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        std::fs::write(&cli, "").map_err(|e| e.to_string())?;
        if !home.join(OPENCODE).exists() {
            std::fs::write(home.join(OPENCODE), MINE).map_err(|e| e.to_string())?;
        }
        let mut app = App::create(session_with(&config), preferences, None, None)
            .with_agent_access()
            .with_ai_apps(homes(&home), &cli, at_start);
        app.refresh();
        let mut desk = Self {
            app,
            ctx: egui::Context::default(),
            home,
        };
        desk.settle()?;
        Ok(desk)
    }

    /// Run the frame hooks until the worker is done.
    fn settle(&mut self) -> Result<(), String> {
        let ctx = self.ctx.clone();
        let quiet = waits_until(&ctx, &mut self.app, |app| {
            app.ai_apps_tick(&ctx);
            app.agent_access_tick(&ctx);
            !app.ai_apps_working()
        });
        quiet.then_some(()).ok_or_else(|| "still working".into())
    }

    fn text(&self) -> Result<String, String> {
        std::fs::read_to_string(self.home.join(OPENCODE)).map_err(|e| e.to_string())
    }

    fn sees(&mut self, words: &str) -> Result<bool, String> {
        paints_text_tall(&self.ctx, &mut self.app, words)
    }

    fn tap(&mut self, id: &str) -> Result<(), String> {
        tap_id(&self.ctx, &mut self.app, id)?;
        self.settle()
    }

    fn done(self) {
        drop(self.app);
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

const MINE: &str = "{\n  // mine\n  \"mcp\": {\n    \"other\": {\"command\": [\"o\"]}\n  }\n}\n";

fn homes(home: &Path) -> ClientHomes {
    ClientHomes {
        home: Some(home.to_owned()),
        xdg_config: Some(home.join("xdg")),
        ..ClientHomes::default()
    }
}

fn ready() -> Preferences {
    Preferences {
        setup_wizard_seen: true,
        ..Preferences::default()
    }
}

#[test]
fn a_newcomer_connects_opencode_with_one_click_and_disconnects_it() -> Result<(), String> {
    let mut desk = Desk::new("ai-connect", false, ready())?;
    assert_eq!(
        desk.text()?,
        MINE,
        "a development build writes nothing itself"
    );
    let ctx = desk.ctx.clone();
    authoring::tests::tap(&ctx, &mut desk.app, "Help")?;
    authoring::tests::tap(&ctx, &mut desk.app, "Connect AI assistants…")?;
    assert!(
        desk.sees("turns on Let AI agents connect")?,
        "she is told first"
    );
    assert!(desk.sees("Not connected")?);

    desk.tap("button:Connect OpenCode")?;
    let text = desk.text()?;
    assert!(
        text.contains("\"pcbcraft\"") && text.contains("// mine"),
        "{text}"
    );
    assert!(text.contains("\"other\""), "{text}");
    assert!(desk.app.preferences.let_agents_connect);
    assert!(desk.app.agent_access.port().is_some(), "the window listens");
    assert!(desk.sees("Connected")? && desk.sees("OpenCode is connected")?);

    desk.tap("button:Disconnect OpenCode")?;
    assert_eq!(desk.text()?, MINE);
    assert!(!desk.app.preferences.let_agents_connect);
    assert!(desk.app.agent_access.port().is_none());
    assert!(desk.sees("Not connected")?);
    desk.tap("button:Done")?;
    assert!(!desk.sees("Not connected")?);
    desk.done();
    Ok(())
}

#[test]
fn a_newcomer_finds_the_entry_added_at_the_start_and_takes_it_out() -> Result<(), String> {
    let mut desk = Desk::new("ai-start", true, ready())?;
    let text = desk.text()?;
    assert!(
        text.contains("\"pcbcraft\"") && text.contains("// mine"),
        "{text}"
    );
    assert!(
        desk.app.message.contains("OpenCode"),
        "{}",
        desk.app.message
    );
    assert!(
        !desk.app.preferences.let_agents_connect,
        "window access stays off"
    );

    // The next start changes nothing and says nothing.
    let cli = desk.home.join("pcbcraft-cli");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let next = App::create(shared, desk.app.preferences.clone(), None, None);
    desk.app = next.with_ai_apps(homes(&desk.home), &cli, true);
    desk.settle()?;
    assert_eq!(desk.text()?, text);
    assert!(!desk.app.message.contains("OpenCode"));

    desk.app.open_preferences(crate::preferences::TAB_ASSISTANT);
    desk.tap("checkbox:Make PCBCraft available to AI apps on this computer")?;
    assert_eq!(desk.text()?, MINE);
    desk.done();
    Ok(())
}

#[test]
fn a_newcomer_disconnects_resets_assistant_prefs_and_stays_disconnected_at_next_start()
-> Result<(), String> {
    let mut desk = Desk::new("ai-disconnect-reset", false, ready())?;
    let ctx = desk.ctx.clone();
    authoring::tests::tap(&ctx, &mut desk.app, "Help")?;
    authoring::tests::tap(&ctx, &mut desk.app, "Connect AI assistants…")?;
    desk.tap("button:Connect OpenCode")?;
    desk.tap("button:Disconnect OpenCode")?;
    assert_eq!(desk.text()?, MINE);
    assert!(
        desk.app
            .preferences
            .ai_apps_left_out
            .iter()
            .any(|id| id == "opencode"),
        "disconnect is remembered"
    );

    desk.app.open_preferences(crate::preferences::TAB_ASSISTANT);
    desk.tap("checkbox:Make PCBCraft available to AI apps on this computer")?;
    assert!(
        !desk.app.preferences.connect_ai_apps,
        "automatic setup is off"
    );
    desk.tap("checkbox:Show assistant")?;
    desk.tap("button:Reset to defaults")?;
    assert!(
        desk.app.preferences.assistant_enabled,
        "other assistant fields reset"
    );
    assert!(
        !desk.app.preferences.connect_ai_apps,
        "reset does not turn automatic setup on"
    );
    assert!(
        desk.app
            .preferences
            .ai_apps_left_out
            .iter()
            .any(|id| id == "opencode"),
        "reset keeps the disconnect list"
    );
    assert_eq!(
        desk.text()?,
        MINE,
        "the settings file stays clean after reset"
    );

    let mut prefs = desk.app.preferences.clone();
    prefs.connect_ai_apps = true;
    let cli = desk.home.join("pcbcraft-cli");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let next = App::create(shared, prefs, None, None);
    desk.app = next.with_ai_apps(homes(&desk.home), &cli, true);
    desk.settle()?;
    assert_eq!(
        desk.text()?,
        MINE,
        "the next start with automatic setup on still skips this assistant"
    );

    desk.app.open_ai_apps();
    desk.tap("button:Connect OpenCode")?;
    let text = desk.text()?;
    assert!(
        text.contains("\"pcbcraft\"") && text.contains("// mine"),
        "{text}"
    );
    assert!(
        !desk
            .app
            .preferences
            .ai_apps_left_out
            .iter()
            .any(|id| id == "opencode"),
        "connect clears the disconnect list"
    );
    desk.done();
    Ok(())
}

#[test]
fn an_assistant_she_disconnected_stays_disconnected_at_the_next_start() -> Result<(), String> {
    let preferences = Preferences {
        ai_apps_left_out: vec!["opencode".into()],
        ..ready()
    };
    let desk = Desk::new("ai-left-out", true, preferences)?;
    assert_eq!(desk.text()?, MINE);
    desk.done();
    Ok(())
}

#[test]
fn an_entry_that_could_not_be_taken_out_is_named_and_tried_again() -> Result<(), String> {
    let mut desk = Desk::new("ai-retry", true, ready())?;
    let ours = desk.text()?;
    std::fs::write(desk.home.join(OPENCODE), "{ not json").map_err(|e| e.to_string())?;
    desk.app.preferences.connect_ai_apps = false;
    desk.settle()?;
    assert!(
        desk.app.message.contains("OpenCode was not changed"),
        "{}",
        desk.app.message
    );

    // She repairs the file, our entry still in it, and starts the app again.
    std::fs::write(desk.home.join(OPENCODE), ours).map_err(|e| e.to_string())?;
    let cli = desk.home.join("pcbcraft-cli");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let next = App::create(shared, desk.app.preferences.clone(), None, None);
    desk.app = next.with_ai_apps(homes(&desk.home), &cli, true);
    desk.settle()?;
    assert_eq!(desk.text()?, MINE);
    assert!(!desk.app.preferences.ai_apps_remove_again);
    desk.done();
    Ok(())
}

#[test]
fn an_entry_made_at_the_start_goes_without_letting_agents_in() -> Result<(), String> {
    let mut desk = Desk::new("ai-only-remove", true, ready())?;
    desk.app.open_ai_apps();
    assert!(desk.sees("Let AI agents connect is off")?);
    desk.tap("button:Disconnect OpenCode")?;
    assert_eq!(desk.text()?, MINE);
    assert!(!desk.app.preferences.let_agents_connect);
    desk.done();
    Ok(())
}

#[test]
fn an_entry_of_her_own_is_shown_and_never_changed() -> Result<(), String> {
    let mut desk = Desk::new("ai-own", false, ready())?;
    let own = r#"{"mcp": {"pcbcraft": {"command": ["node", "mine.js"]}}}"#;
    std::fs::write(desk.home.join(OPENCODE), own).map_err(|e| e.to_string())?;
    desk.app.open_ai_apps();
    assert!(desk.sees("pcbcraft entry of your own")?);
    assert!(!on_screen(
        &desk.ctx.clone(),
        &mut desk.app,
        "button:Connect OpenCode"
    ));
    assert_eq!(desk.text()?, own);
    desk.done();
    Ok(())
}

#[test]
fn a_window_the_desktop_app_did_not_arm_touches_no_assistant() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, ready(), None, None);
    let before = app.message.clone();
    app.ai_apps_tick(&egui::Context::default());
    assert!(!app.ai_apps_working());
    assert_eq!(app.message, before);
    Ok(())
}
