//! Stories for "Let AI agents connect": an agent started with no address works in this window.
use super::super::*;
use super::support::*;
use pcbcraft_mcp::{DocumentHub, ToolSet, WindowLink, serve_window};

/// What an agent's program does: a handshake, then `calls`, against the window whose connection
/// file is in `folder`. Gives the reply to each call.
fn agent(
    folder: std::path::PathBuf,
    calls: Vec<Value>,
) -> std::thread::JoinHandle<Result<Vec<Value>, String>> {
    std::thread::spawn(move || {
        let mut lines = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}).to_string();
        for (id, call) in calls.iter().enumerate() {
            let request = json!({"jsonrpc":"2.0","id":id + 1,"method":"tools/call","params":call});
            lines.push('\n');
            lines.push_str(&request.to_string());
        }
        lines.push('\n');
        let hub = DocumentHub::new(pcbcraft_engine::Session::default(), None)?;
        let mut out = vec![];
        serve_window(
            &mut lines.as_bytes(),
            &mut out,
            &hub,
            &WindowLink::new(folder),
            ToolSet::Core,
        )?;
        String::from_utf8_lossy(&out)
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str(line).map_err(|e| e.to_string()))
            .collect()
    })
}

/// Draw frames until the agent is done, as the desktop does while one works.
fn work(
    ctx: &egui::Context,
    app: &mut App,
    agent: std::thread::JoinHandle<Result<Vec<Value>, String>>,
) -> Result<Vec<Value>, String> {
    let done = waits_until(ctx, app, |app| {
        app.agent_access_tick(ctx);
        agent.is_finished()
    });
    if !done {
        return Err("the agent never finished".into());
    }
    app.refresh();
    agent.join().map_err(|_| "the agent's thread failed")?
}

fn files_in(folder: &std::path::Path) -> usize {
    std::fs::read_dir(folder).map_or(0, |entries| entries.flatten().count())
}

#[test]
fn a_newcomer_lets_an_agent_into_the_window_and_shuts_it_out_again() -> Result<(), String> {
    let (config, home) = private_config("agent-access")?;
    let control = config.subfolder("control")?;
    let session = session_with(&config);
    let mut app = App::create(session, Preferences::default(), None, None).with_agent_access();
    app.preferences.setup_wizard_seen = true;
    app.refresh();
    let ctx = egui::Context::default();
    app.agent_access_tick(&ctx);
    assert_eq!(files_in(&control), 0, "nothing listens until she says so");

    app.open_preferences(crate::preferences::TAB_ASSISTANT);
    assert!(paints_text_tall(&ctx, &mut app, "No agent can reach")?);
    tap_id(&ctx, &mut app, "checkbox:Let AI agents connect")?;
    app.agent_access_tick(&ctx);
    assert!(paints_text_tall(&ctx, &mut app, "works in this window")?);
    assert_eq!(files_in(&control), 1);

    let file = home.join("bench.pcbcraft").to_string_lossy().into_owned();
    let calls = vec![
        json!({"name":"component.add","arguments":{"kind":"resistor","position":{"x":30,"y":20}}}),
        json!({"name":"save","arguments":{"path":&file}}),
        json!({"name":"design.list_open","arguments":{}}),
        json!({"name":"new_design","arguments":{}}),
        json!({"name":"open","arguments":{"path":home.join("missing.pcbcraft")}}),
        json!({"name":"open","arguments":{"path":&file}}),
    ];
    let replies = work(&ctx, &mut app, agent(control.clone(), calls))?;
    let failed: Vec<bool> = replies
        .iter()
        .map(|r| r["result"]["isError"] == true)
        .collect();
    assert_eq!(
        failed,
        [false, false, false, false, true, false],
        "{replies:?}"
    );
    let listed = &replies[2]["result"]["structuredContent"];
    assert!(listed.to_string().contains("\"dirty\":false"), "{listed}");
    assert_eq!(app.project.components.len(), 1, "the window shows the part");
    assert_eq!(app.path, file, "and the file the agent opened");
    assert!(!app.setup_wizard.open, "no question an agent cannot answer");

    tap_id(&ctx, &mut app, "checkbox:Let AI agents connect")?;
    app.agent_access_tick(&ctx);
    assert_eq!(files_in(&control), 0, "turned off, its file is gone");
    assert!(app.agent_access.port().is_none());

    app.preferences.let_agents_connect = true;
    app.agent_access_tick(&ctx);
    assert_eq!(files_in(&control), 1);
    drop(app);
    assert_eq!(files_in(&control), 0, "closing the app removes it too");
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn a_newcomer_retries_when_agents_cannot_connect() -> Result<(), String> {
    let (config, home) = private_config("agent-retry-ui")?;
    let control = config.subfolder("control")?;
    if control.exists() {
        if control.is_dir() {
            std::fs::remove_dir_all(&control).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&control).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(&control, "block").map_err(|e| e.to_string())?;
    let session = session_with(&config);
    let mut app = App::create(session, Preferences::default(), None, None).with_agent_access();
    app.preferences.setup_wizard_seen = true;
    app.refresh();
    let ctx = egui::Context::default();
    app.open_preferences(crate::preferences::TAB_ASSISTANT);
    tap_id(&ctx, &mut app, "checkbox:Let AI agents connect")?;
    app.agent_access_tick(&ctx);
    assert!(paints_text_tall(&ctx, &mut app, "cannot connect")?);
    assert!(paints_text_tall(&ctx, &mut app, "Try again")?);
    std::fs::remove_file(&control).map_err(|e| e.to_string())?;
    std::fs::create_dir(&control).map_err(|e| e.to_string())?;
    tap(&ctx, &mut app, "Try again")?;
    app.agent_access_tick(&ctx);
    assert!(paints_text_tall(&ctx, &mut app, "works in this window")?);
    assert!(app.agent_access.port().is_some());
    drop(app);
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn a_window_the_desktop_app_did_not_arm_opens_no_port() -> Result<(), String> {
    let (config, home) = private_config("agent-unarmed")?;
    let preferences = Preferences {
        let_agents_connect: true,
        ..Preferences::default()
    };
    let mut app = App::create(session_with(&config), preferences, None, None);
    app.agent_access_tick(&egui::Context::default());
    let port = app.agent_access.port();
    let _ = std::fs::remove_dir_all(&home);
    assert!(port.is_none());
    Ok(())
}

#[test]
fn an_agent_sees_the_window_as_she_does() -> Result<(), String> {
    let (config, home) = private_config("agent-picture")?;
    let preferences = Preferences {
        setup_wizard_seen: true,
        let_agents_connect: true,
        ..Preferences::default()
    };
    let session = session_with(&config);
    let mut app = App::create(session, preferences, None, None).with_agent_access();
    let ctx = egui::Context::default();
    app.agent_access_tick(&ctx);
    let ask = || vec![json!({"name":"screenshot","arguments":{"view":"window"}})];
    // The desktop hands the frame back as an event; here the test is the desktop.
    let working = agent(config.subfolder("control")?, ask());
    let started = pcbcraft_clock::instant_now();
    let mut events = vec![];
    while !working.is_finished() && started.elapsed() < std::time::Duration::from_secs(60) {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: std::mem::take(&mut events),
                ..Default::default()
            },
            |ui| app.agent_access_tick(ui.ctx()),
        );
        out.textures_delta.clear();
        for command in out.viewport_output.values().flat_map(|v| &v.commands) {
            if let egui::ViewportCommand::Screenshot(user_data) = command {
                events.push(egui::Event::Screenshot {
                    viewport_id: egui::ViewportId::ROOT,
                    user_data: user_data.clone(),
                    image: std::sync::Arc::new(egui::ColorImage::filled(
                        [2400, 1200],
                        egui::Color32::RED,
                    )),
                });
            }
        }
    }
    let replies = working.join().map_err(|_| "the agent's thread failed")??;
    let picture = &replies[0]["result"]["content"][0];
    assert_eq!(
        picture["mimeType"], "image/png",
        "{}",
        replies[0]["result"]["isError"]
    );
    // The size sits at a fixed place in a PNG, so its base64 text starts the same way each time.
    let data = picture["data"].as_str().unwrap_or_default();
    // 2000 by 1000: scaled down to the longest side allowed.
    assert!(
        data.starts_with("iVBORw0KGgoAAAANSUhEUgAAB9AAAAPo"),
        "{:.40}",
        data
    );

    // Minimised, it says so at once.
    let started = pcbcraft_clock::instant_now();
    let working = agent(config.subfolder("control")?, ask());
    while !working.is_finished() && started.elapsed() < std::time::Duration::from_secs(60) {
        let mut raw = egui::RawInput::default();
        let info = egui::ViewportInfo {
            minimized: Some(true),
            ..Default::default()
        };
        raw.viewports.insert(egui::ViewportId::ROOT, info);
        let mut out = ctx.run_ui(raw, |ui| app.agent_access_tick(ui.ctx()));
        out.textures_delta.clear();
    }
    let replies = working.join().map_err(|_| "the agent's thread failed")??;
    pcbcraft_clock::time_limit(
        "saying the window is minimised",
        started.elapsed(),
        std::time::Duration::from_secs(6),
    );
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(replies[0].to_string().contains("minimised"));
    drop(app);
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}
