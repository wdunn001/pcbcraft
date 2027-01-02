//! The machine library commands: list, install, duplicate, update, save, hide and remove.
//!
//! Context: issue #1167. Built-in machines, the person's own machines and the project's
//! copies are one library; these tests run the commands the window and the MCP tools run.
//!
//! # Dependencies
//! - crates/engine/src/machines.rs
//! - crates/engine/src/user_config.rs (a private folder per test)
use pcbcraft_doc::{LayerConnectionMethod, ViaRivet, WorkArea};
use pcbcraft_engine::{Session, user_config::UserConfig};
use serde_json::{Value, json};

fn laser_with_rivets_on_disk(folder: &std::path::Path, id: &str) -> Result<(), String> {
    let mut profile = pcbcraft_io::blank_machine("laser_galvo", id, "Shop laser")?;
    profile.work_area = WorkArea {
        x: 150.0,
        y: 150.0,
        ..Default::default()
    };
    profile.laser.via_rivet = Some("M0.9x2.5".into());
    profile.laser.rivet = vec![ViaRivet {
        name: "M0.9x2.5".into(),
        barrel_mm: 0.9,
        length_mm: 2.5,
        head_mm: None,
        pad_mm: Some(1.8),
    }];
    profile.validate().map_err(|e| e.to_string())?;
    let machines = folder.join("machines");
    std::fs::create_dir_all(&machines).map_err(|e| e.to_string())?;
    std::fs::write(
        machines.join(format!("{id}.toml")),
        pcbcraft_io::machine_profile_to_toml(&profile)?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn laser_rivet_rows_in_toml(path: &std::path::Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(text
        .lines()
        .filter(|l| l.starts_with("[[laser.rivet]]"))
        .count())
}

fn session(tag: &str) -> (Session, std::path::PathBuf) {
    let folder =
        std::env::temp_dir().join(format!("pcbcraft-machines-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut s = Session::default();
    s.config = UserConfig::in_folder(&folder);
    (s, folder)
}

fn run(s: &mut Session, command: &str, params: Value) -> Result<Value, String> {
    s.execute(command, params, None)
        .map(|v| v.get("result").cloned().unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

fn cards(s: &mut Session, params: Value) -> Result<Vec<Value>, String> {
    let list = run(s, "machine.library_list", params)?;
    Ok(list["machines"].as_array().cloned().unwrap_or_default())
}

#[test]
fn built_in_machines_are_listed_as_ordinary_cards() -> Result<(), String> {
    let (mut s, folder) = session("list");
    let all = cards(&mut s, json!({}))?;
    for built in pcbcraft_io::builtin_machine_profile_ids() {
        assert!(
            all.iter()
                .any(|c| c["id"] == *built && c["source"] == "built_in"),
            "{built} is a built-in card"
        );
    }
    let revision = s.revision;
    run(
        &mut s,
        "machine.library_list",
        json!({"kind": "pick_place"}),
    )?;
    assert_eq!(s.revision, revision, "listing is not an edit");
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_hidden_built_in_leaves_the_list_but_never_the_files() -> Result<(), String> {
    let (mut s, folder) = session("hide");
    run(&mut s, "machine.library_hide", json!({"id": "neoden-yy1"}))?;
    assert!(
        !cards(&mut s, json!({}))?
            .iter()
            .any(|c| c["id"] == "neoden-yy1")
    );
    let shown = cards(&mut s, json!({"include_hidden": true}))?;
    assert!(
        shown
            .iter()
            .any(|c| c["id"] == "neoden-yy1" && c["hidden"] == true)
    );
    assert!(
        run(
            &mut s,
            "machine.library_remove",
            json!({"id": "neoden-yy1"})
        )
        .is_err(),
        "a built-in machine cannot be deleted"
    );
    assert!(
        run(
            &mut s,
            "machine.library_hide",
            json!({"id": "nothing-here"})
        )
        .is_err()
    );
    run(
        &mut s,
        "machine.library_hide",
        json!({"id": "neoden-yy1", "hidden": false}),
    )?;
    assert!(
        cards(&mut s, json!({}))?
            .iter()
            .any(|c| c["id"] == "neoden-yy1")
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_session_with_no_folder_refuses_a_save_in_one_plain_sentence() -> Result<(), String> {
    let mut s = Session::default();
    let refusal = run(
        &mut s,
        "machine.add",
        json!({"kind": "cnc_mill", "name": "Bench", "keep_in_my_machines": true}),
    )
    .err()
    .ok_or("a detached session cannot keep a machine")?;
    assert!(refusal.contains("no folder"), "{refusal}");
    assert!(s.project.machine_profiles.is_empty(), "nothing half-added");
    Ok(())
}

#[test]
fn duplicate_remembers_its_source_and_keeps_the_built_in_unchanged() -> Result<(), String> {
    let (mut s, folder) = session("dup");
    let made = run(
        &mut s,
        "machine.duplicate",
        json!({"id": "neoden-yy1", "name": "My placer", "keep_in_my_machines": true}),
    )?;
    assert_eq!(made["id"], "my-placer");
    let copy = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "my-placer")
        .ok_or("the copy is on the project")?;
    assert_eq!(
        copy.based_on.as_ref().map(|b| b.id.as_str()),
        Some("neoden-yy1")
    );
    assert!(folder.join("machines").join("my-placer.toml").is_file());
    let mine = cards(&mut s, json!({"scope": "mine"}))?;
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0]["in_project"], true);
    assert_eq!(mine[0]["copy_state"], "same");
    // A second duplicate under the same name gets a free id.
    let again = run(
        &mut s,
        "machine.duplicate",
        json!({"id": "neoden-yy1", "name": "My placer"}),
    )?;
    assert_eq!(again["id"], "my-placer-2");
    run(&mut s, "machine.library_remove", json!({"id": "my-placer"}))?;
    assert!(cards(&mut s, json!({"scope": "mine"}))?.is_empty());
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_project_copy_stays_put_until_it_is_updated_from_the_library() -> Result<(), String> {
    let (mut s, folder) = session("update");
    run(
        &mut s,
        "machine.add",
        json!({"kind": "cnc_mill", "name": "Shop mill", "keep_in_my_machines": true}),
    )?;
    let file = folder.join("machines").join("shop-mill.toml");
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let mut newer = pcbcraft_io::machine_profile_from_toml(&text)?;
    newer.version += 1;
    newer.notes = "Re-measured.".into();
    std::fs::write(&file, pcbcraft_io::machine_profile_to_toml(&newer)?)
        .map_err(|e| e.to_string())?;
    let card = cards(&mut s, json!({"scope": "mine"}))?
        .into_iter()
        .next()
        .ok_or("the machine is listed")?;
    assert_eq!(card["copy_state"], "library_newer");
    let before = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-mill")
        .map(|m| m.notes.clone());
    assert_ne!(
        before.as_deref(),
        Some("Re-measured."),
        "the copy did not move"
    );
    let answer = run(
        &mut s,
        "machine.update_from_library",
        json!({"id": "shop-mill"}),
    )?;
    assert!(
        answer["changed"]
            .as_array()
            .is_some_and(|c| c.iter().any(|k| k == "notes")),
        "{answer}"
    );
    let after = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-mill");
    assert_eq!(after.map(|m| m.notes.as_str()), Some("Re-measured."));
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn install_copies_once_and_a_machine_with_an_unknown_dialect_is_refused() -> Result<(), String> {
    let (mut s, folder) = session("install");
    run(&mut s, "machine.install", json!({"id": "neoden-yy1"}))?;
    assert!(run(&mut s, "machine.install", json!({"id": "neoden-yy1"})).is_err());
    assert!(run(&mut s, "machine.install", json!({"id": "no-such"})).is_err());
    run(
        &mut s,
        "machine.add",
        json!({"kind": "pick_place", "name": "Odd placer"}),
    )?;
    let dir = folder.join("out");
    let refusal = run(
        &mut s,
        "placement_job.export",
        json!({"machine": "odd-placer", "directory": dir.to_string_lossy(), "side": "both", "layout": "native"}),
    )
    .err()
    .ok_or("a machine with no writer for its dialect is refused")?;
    assert!(!refusal.is_empty());
    run(
        &mut s,
        "placement_yy1.export",
        json!({"machine": "neoden-yy1", "directory": dir.to_string_lossy(), "side": "both", "layout": "native"}),
    )?;
    assert!(
        dir.join("Top.csv").is_file(),
        "the old command name still works"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn old_project_files_load_with_machine_defaults() -> Result<(), String> {
    // A machine stored by an older program has none of the library fields.
    let text = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../machine-profiles/neoden-yy1.toml"),
    )
    .map_err(|e| e.to_string())?;
    let old: String = text
        .lines()
        .filter(|l| {
            !["schema_version", "version", "source", "retrieved"]
                .iter()
                .any(|k| l.starts_with(&format!("{k} ")) || l.starts_with(&format!("{k}=")))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let machine = pcbcraft_io::machine_profile_from_toml(&old)?;
    assert_eq!(machine.version, 0, "a missing version reads as 0");
    assert!(machine.based_on.is_none());
    Ok(())
}

#[test]
fn the_puhui_t_962a_is_a_built_in_reflow_oven_with_its_sourced_figures() -> Result<(), String> {
    let (mut s, folder) = session("oven-builtin");
    let ovens = cards(&mut s, json!({"kind": "reflow_oven"}))?;
    let oven = ovens
        .iter()
        .find(|c| c["id"] == "puhui-t-962a")
        .ok_or("the T-962A is listed under the reflow oven kind")?;
    assert_eq!(oven["source"], "built_in");
    assert_eq!(oven["work_area"]["x"], 300.0);
    assert_eq!(oven["work_area"]["y"], 320.0);
    assert_eq!(oven["rated_power_w"], 1500.0);
    assert_eq!(oven["max_temp_c"], 280.0);
    assert_eq!(oven["profile_count"], 8);
    run(&mut s, "machine.install", json!({"id": "puhui-t-962a"}))?;
    let in_project = cards(&mut s, json!({"kind": "reflow_oven"}))?;
    assert!(
        in_project
            .iter()
            .any(|c| c["id"] == "puhui-t-962a" && c["in_project"] == true),
        "the oven joins the project"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn every_kind_can_start_blank_be_kept_and_join_the_project() -> Result<(), String> {
    for kind in [
        "pick_place",
        "laser_galvo",
        "laser_gantry",
        "cnc_mill",
        "uv_printer",
        "reflow_oven",
        "other",
    ] {
        let (mut s, folder) = session(&format!("blank-{kind}"));
        let made = run(
            &mut s,
            "machine.add",
            json!({"kind": kind, "name": "Bench machine", "keep_in_my_machines": true, "add_to_project": true}),
        )?;
        assert!(made.is_object(), "{kind} was created");
        assert!(
            s.project
                .machine_profiles
                .iter()
                .any(|m| m.kind == kind && m.name == "Bench machine"),
            "{kind} joins the project"
        );
        let mine = cards(&mut s, json!({"scope": "mine", "kind": kind}))?;
        assert_eq!(mine.len(), 1, "{kind} is kept in My machines");
        let _ = std::fs::remove_dir_all(folder);
    }
    let (mut s, folder) = session("blank-unknown");
    assert!(
        run(
            &mut s,
            "machine.add",
            json!({"kind": "toaster", "name": "x"})
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn oven_and_other_machines_refuse_another_kinds_tables() -> Result<(), String> {
    let mut oven = pcbcraft_io::blank_machine("reflow_oven", "oven", "Oven")?;
    oven.reflow_oven.rated_power_w = Some(1500.0);
    oven.validate()?;
    oven.reflow_oven.rated_power_w = Some(-1.0);
    assert!(oven.validate().is_err());
    let mut other = pcbcraft_io::blank_machine("other", "thing", "Thing")?;
    other.reflow_oven.profile_count = 3;
    assert!(other.validate().is_err());
    let mut mill = pcbcraft_io::blank_machine("cnc_mill", "mill", "Mill")?;
    mill.reflow_oven.profile_count = 3;
    assert!(mill.validate().is_err());
    Ok(())
}

#[test]
fn reflow_oven_profiles_can_be_added_listed_and_removed() -> Result<(), String> {
    let (mut s, folder) = session("profiles");
    // Install the built-in oven first.
    run(&mut s, "machine.install", json!({"id": "puhui-t-962a"}))?;
    // Add a profile.
    let made = run(
        &mut s,
        "reflow.profile_add",
        json!({
            "machine": "puhui-t-962a",
            "profile": {
                "id": "sac305-standard",
                "name": "Standard SAC305",
                "stages": [
                    {"name": "preheat", "target_c": 150.0, "time_s": 120.0},
                    {"name": "reflow", "target_c": 245.0, "time_s": 45.0}
                ]
            }
        }),
    )?;
    assert_eq!(made["profile_count"], 1);
    // List profiles.
    let list = run(&mut s, "reflow.profile_list", json!({"id": "puhui-t-962a"}))?;
    let profiles = list["profiles"].as_array().ok_or("profiles is an array")?;
    assert!(
        profiles.iter().any(|p| p["name"] == "Standard SAC305"),
        "the new profile is listed"
    );
    // Remove the profile.
    run(
        &mut s,
        "reflow.profile_remove",
        json!({"machine": "puhui-t-962a", "profile": "sac305-standard"}),
    )?;
    let list2 = run(&mut s, "reflow.profile_list", json!({"id": "puhui-t-962a"}))?;
    let profiles2 = list2["profiles"].as_array().ok_or("profiles is an array")?;
    assert!(
        !profiles2.iter().any(|p| p["name"] == "Standard SAC305"),
        "the removed profile is gone"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn adding_a_second_laser_keeps_rivets_when_the_board_already_has_connection_data()
-> Result<(), String> {
    let (mut s, folder) = session("laser-rivets-second");
    laser_with_rivets_on_disk(&folder, "shop-laser-a")?;
    laser_with_rivets_on_disk(&folder, "shop-laser-b")?;
    run(
        &mut s,
        "board.layer_connection.set",
        json!({
            "method": "rivet",
            "via_rivet": "M1.0x3.0",
            "rivet": [{
                "name": "M1.0x3.0",
                "barrel_mm": 1.0,
                "length_mm": 3.0,
                "pad_mm": 2.0
            }]
        }),
    )?;
    let board_before = s.project.board.layer_connection.clone();
    let added = run(&mut s, "machine.add", json!({"preset": "shop-laser-b"}))?;
    assert_eq!(
        added["board_rivets_applied"], false,
        "the result says rivets were not moved onto the board"
    );
    assert_eq!(
        s.project.board.layer_connection, board_before,
        "existing board connection data is unchanged"
    );
    let on_project = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-laser-b")
        .ok_or("the second laser is on the project")?;
    assert_eq!(on_project.laser.via_rivet.as_deref(), Some("M0.9x2.5"));
    assert_eq!(on_project.laser.rivet.len(), 1);
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn plated_defaults_with_no_rivet_data_still_take_a_new_laser_rivet_settings() -> Result<(), String>
{
    let (mut s, folder) = session("laser-rivets-plated-empty");
    laser_with_rivets_on_disk(&folder, "shop-laser")?;
    assert!(
        s.project.board.layer_connection.is_empty(),
        "plated defaults count as empty for rivet migration"
    );
    let added = run(&mut s, "machine.add", json!({"preset": "shop-laser"}))?;
    assert_eq!(
        added["board_rivets_applied"], true,
        "rivets moved onto the board"
    );
    assert_eq!(s.project.board.layer_connection.rivet.len(), 1);
    let on_project = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-laser")
        .ok_or("the laser is on the project")?;
    assert!(
        on_project.laser.rivet.is_empty() && on_project.laser.via_rivet.is_none(),
        "rivets cleared from the project copy after they moved to the board"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn plated_stays_plated_after_laser_rivets_when_the_user_changed_connection_rules()
-> Result<(), String> {
    let (mut s, folder) = session("layer-connection-plated-reopen");
    laser_with_rivets_on_disk(&folder, "shop-laser")?;
    run(
        &mut s,
        "board.layer_connection.set",
        json!({"method": "soldered_wire"}),
    )?;
    run(&mut s, "machine.add", json!({"preset": "shop-laser"}))?;
    run(
        &mut s,
        "board.layer_connection.set",
        json!({"method": "plated"}),
    )?;
    let bytes = pcbcraft_io::save_bytes(&s.project)?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    let reopened = pcbcraft_io::load_text_for_open(&text)?;
    reopened.validate()?;
    assert_eq!(
        reopened.board.layer_connection.method,
        LayerConnectionMethod::Plated,
        "reopening keeps plated after the user chose it through the command"
    );
    assert_eq!(reopened.rivet_via_size(), None);
    let on_project = reopened
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-laser")
        .ok_or("the laser is still on the project")?;
    assert_eq!(on_project.laser.via_rivet.as_deref(), Some("M0.9x2.5"));
    assert_eq!(on_project.laser.rivet.len(), 1);
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn adding_a_user_laser_moves_rivets_to_the_board_instead_of_dropping_them() -> Result<(), String> {
    let (mut s, folder) = session("laser-rivets-add");
    laser_with_rivets_on_disk(&folder, "shop-laser")?;
    let added = run(&mut s, "machine.add", json!({"preset": "shop-laser"}))?;
    assert_eq!(added["board_rivets_applied"], true);
    assert_eq!(
        s.project.board.layer_connection.rivet.len(),
        1,
        "the rivet list moved onto the board"
    );
    assert_eq!(
        s.project.board.layer_connection.via_rivet.as_deref(),
        Some("M0.9x2.5")
    );
    let on_project = s
        .project
        .machine_profiles
        .iter()
        .find(|m| m.id == "shop-laser")
        .ok_or("the laser is on the project")?;
    assert!(
        on_project.laser.rivet.is_empty() && on_project.laser.via_rivet.is_none(),
        "the project copy does not keep rivets on the machine"
    );
    assert_eq!(
        laser_rivet_rows_in_toml(&folder.join("machines").join("shop-laser.toml"))?,
        1,
        "the folder file was untouched"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_refused_add_with_keep_in_my_machines_leaves_the_library_file_unchanged() -> Result<(), String>
{
    let (mut s, folder) = session("laser-rivets-refused-add");
    laser_with_rivets_on_disk(&folder, "shop-laser")?;
    let path = folder.join("machines").join("shop-laser.toml");
    run(&mut s, "machine.add", json!({"preset": "shop-laser"}))?;
    let before = std::fs::read(&path).map_err(|e| e.to_string())?;
    let refusal = run(
        &mut s,
        "machine.add",
        json!({
            "preset": "commarker-b6-mopa",
            "id": "shop-laser",
            "keep_in_my_machines": true,
            "add_to_project": true
        }),
    )
    .err()
    .ok_or("duplicate id on the project is refused")?;
    assert!(
        refusal.contains("already exists"),
        "the refusal names the duplicate: {refusal}"
    );
    let after = std::fs::read(&path).map_err(|e| e.to_string())?;
    assert_eq!(
        before, after,
        "the library file stayed byte-for-byte the same"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn saving_a_project_laser_to_the_library_keeps_rivet_rows_on_disk() -> Result<(), String> {
    let (mut s, folder) = session("laser-rivets-save");
    laser_with_rivets_on_disk(&folder, "shop-laser")?;
    run(&mut s, "machine.add", json!({"preset": "shop-laser"}))?;
    assert_eq!(
        laser_rivet_rows_in_toml(&folder.join("machines").join("shop-laser.toml"))?,
        1,
        "adding did not strip the library file"
    );
    run(&mut s, "machine.library_save", json!({"id": "shop-laser"}))?;
    assert_eq!(
        laser_rivet_rows_in_toml(&folder.join("machines").join("shop-laser.toml"))?,
        1,
        "save kept the rivet rows"
    );
    let back = pcbcraft_io::machine_profile_from_toml(
        &std::fs::read_to_string(folder.join("machines").join("shop-laser.toml"))
            .map_err(|e| e.to_string())?,
    )?;
    assert_eq!(back.laser.rivet.len(), 1);
    assert_eq!(back.laser.via_rivet.as_deref(), Some("M0.9x2.5"));
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_profile_cannot_exceed_the_oven_max_temperature() -> Result<(), String> {
    let (mut s, folder) = session("profile-temp");
    run(&mut s, "machine.install", json!({"id": "puhui-t-962a"}))?;
    let err = run(
        &mut s,
        "reflow.profile_add",
        json!({
            "machine": "puhui-t-962a",
            "profile": {
                "id": "too-hot",
                "name": "Too hot",
                "stages": [{"name": "reflow", "target_c": 300.0, "time_s": 45.0}]
            }
        }),
    )
    .err()
    .ok_or("a profile exceeding oven max temp is refused")?;
    assert!(!err.is_empty());
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}
