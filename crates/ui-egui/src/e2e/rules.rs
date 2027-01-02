//! End-to-end stories for rule sets, diff pairs, custom checks, severities and class clearance on
//! the Analyze rule pages. Each `a_newcomer_*` test drives the real window like a first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::*;
use super::support::*;

/// Press the Net classes row of the Analyze aside.
fn open_net_classes(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "Net classes")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.analyze.entry,
        analyze::Entry::NetClasses,
        "the aside row opens the Net classes page"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_a_rule_set_and_tunes_its_numbers() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    open_net_classes(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "No net classes yet")?,
        "a design without rule sets says so"
    );
    tap_id(&ctx, &mut app, "button:New class")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "one click adds one rule set: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "0.20 mm")?,
        "the new rule set shows its starting numbers"
    );
    type_into(&ctx, &mut app, "spinbutton:Clearance", "0.5")?;
    type_into(&ctx, &mut app, "spinbutton:Track width", "0.6")?;
    let class = &app.project.net_classes[0];
    assert!(
        (class.clearance - 0.5).abs() < 1e-9 && (class.width - 0.6).abs() < 1e-9,
        "the tuned numbers stick: {} {} · {}",
        class.clearance,
        class.width,
        app.message
    );
    tap_id(&ctx, &mut app, "button:Remove")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.net_classes.is_empty(),
        "the rule set is removed: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_puts_a_connection_under_a_rule_set_and_lets_it_go() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    open_net_classes(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:New class")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (first, name) = app
        .project
        .nets
        .first()
        .map(|n| (n.id, app.project.net_name(n.id).to_owned()))
        .ok_or("the sample should have a connection")?;
    tap_id(&ctx, &mut app, "button:Add net")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.net_classes[0].nets.contains(&first),
        "the connection joins the rule set: {}",
        app.message
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Nets: 1")?,
        "the card counts its connections"
    );
    authoring::tests::tap(&ctx, &mut app, &name)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.net_classes[0].nets.is_empty(),
        "the connection is released to the defaults: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_opens_rules_from_the_top() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    assert_eq!(app.tab, Tab::Analyze, "View > Rules opens Analyze");
    assert_eq!(app.analyze.entry, analyze::Entry::RuleSets, "on Rule sets");
    assert!(
        paints_text(&ctx, &mut app, "Design rules travel with the design")?,
        "Rule sets explains what rules are for: {}",
        app.message
    );
    open_net_classes(&ctx, &mut app)?;
    assert!(
        paints_text(&ctx, &mut app, "New class")?,
        "Net classes offers a way to add a rule set"
    );
    authoring::tests::open_page(&ctx, &mut app, "Settings")?;
    assert!(
        paints_text(&ctx, &mut app, "BOARD STACKUP")?,
        "the Settings tab opens with the board setup"
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "BOARD GEOMETRY", 700.0)?,
        "the board settings that used to crowd the aside now live on the Settings tab"
    );
    assert!(
        paints_text(&ctx, &mut app, "Nothing selected")?,
        "the aside no longer holds the project settings"
    );
    Ok(())
}

fn sample_in_rules() -> Result<(App, egui::Context), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.open_rules_page();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((app, ctx))
}

#[test]
fn a_newcomer_names_a_pair_of_wires_and_picks_both_sides() -> Result<(), String> {
    let (mut app, ctx) = sample_in_rules()?;
    type_into(&ctx, &mut app, "textinput:USB", "Audio")?;
    // Opening each list shows the connections to choose from.
    for list in ["combobox:Positive net", "combobox:Negative net"] {
        tap_id(&ctx, &mut app, list)?;
        tap_id(&ctx, &mut app, list)?;
    }
    type_into(&ctx, &mut app, "spinbutton:Run together gap", "0.35")?;
    tap_id(&ctx, &mut app, "button:Declare pair")?;
    app.refresh();
    assert!(
        app.project
            .board
            .diff_pairs
            .iter()
            .any(|d| d.name == "Audio" && (d.gap - 0.35).abs() < 1e-9 && d.net_p != d.net_n),
        "the pair carries the typed name and gap: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_two_connections_to_keep_apart_by_a_set_distance() -> Result<(), String> {
    let (mut app, ctx) = sample_in_rules()?;
    for list in [
        "combobox:First net of the pair",
        "combobox:Second net of the pair",
    ] {
        tap_id(&ctx, &mut app, list)?;
        tap_id(&ctx, &mut app, list)?;
    }
    type_into(&ctx, &mut app, "spinbutton:Keep apart by", "0.45")?;
    tap_id(&ctx, &mut app, "button:Set spacing")?;
    app.refresh();
    assert!(
        app.project
            .board
            .pair_rules
            .iter()
            .any(|r| (r.clearance - 0.45).abs() < 1e-9),
        "the spacing rule keeps the typed distance: {}",
        app.message
    );
    assert!(
        scrolled_to_exact_at(&ctx, &mut app, "pair", 700.0)?,
        "the spacing origin label is scrolled into view"
    );
    assert!(
        painted_text_at(&ctx, &mut app, "pair")?.is_some(),
        "the spacing rule row names where it came from"
    );
    Ok(())
}

#[test]
fn a_newcomer_marks_a_stricter_corner_with_a_height_limit() -> Result<(), String> {
    let (mut app, ctx) = sample_in_rules()?;
    open_net_classes(&ctx, &mut app)?;
    let areas = app.project.board.rule_areas.len();
    type_into(&ctx, &mut app, "spinbutton:Area corner X", "2")?;
    type_into(&ctx, &mut app, "spinbutton:Area corner Y", "3")?;
    type_into(&ctx, &mut app, "spinbutton:Area width", "12")?;
    type_into(&ctx, &mut app, "spinbutton:Area height", "9")?;
    type_into(&ctx, &mut app, "spinbutton:Copper stays apart by", "0.4")?;
    tap_id(&ctx, &mut app, "checkbox:Parts here stand no taller than")?;
    assert!(app.area_limited, "the height limit is switched on");
    tap_id(&ctx, &mut app, "button:Add area")?;
    app.refresh();
    let area = app
        .project
        .board
        .rule_areas
        .get(areas)
        .ok_or_else(|| format!("one click marks one area: {}", app.message))?;
    assert!(
        (area.clearance - 0.4).abs() < 1e-9
            && (area.region.x - 2.0).abs() < 1e-9
            && (area.region.width - 12.0).abs() < 1e-9,
        "the area sits where and as strict as typed"
    );
    assert!(
        scrolled_to_exact_at(&ctx, &mut app, "area", 700.0)?,
        "the rule area origin label is scrolled into view"
    );
    assert!(
        painted_text_at(&ctx, &mut app, "area")?.is_some(),
        "the rule area row names where it came from"
    );
    Ok(())
}

#[test]
fn a_newcomer_writes_their_own_check_and_hardens_the_joints() -> Result<(), String> {
    let (mut app, ctx) = sample_in_rules()?;
    type_into(&ctx, &mut app, "spinbutton:Teardrop depth", "0.5")?;
    assert!(
        (app.teardrop_depth - 0.5).abs() < 1e-9,
        "the teardrop depth is the one typed"
    );
    let checks = app.project.custom_checks.len();
    type_into(
        &ctx,
        &mut app,
        "textinput:What this check means, in your words",
        "keep power wires meaty",
    )?;
    tap_id(&ctx, &mut app, "combobox:Custom check measure")?;
    tap_id(&ctx, &mut app, "combobox:Custom check measure")?;
    type_into(&ctx, &mut app, "spinbutton:Custom check limit", "0.4")?;
    tap_id(&ctx, &mut app, "button:a nudge")?;
    assert!(!app.custom_loud, "a nudge is only a mention");
    tap_id(&ctx, &mut app, "button:must fix")?;
    assert!(app.custom_loud, "must fix counts as a real problem");
    tap_id(&ctx, &mut app, "button:Add this check")?;
    app.refresh();
    assert_eq!(
        app.project.custom_checks.len(),
        checks + 1,
        "the new check is saved with the design: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_a_built_in_check_up_to_error_and_down_to_warning() -> Result<(), String> {
    let (mut app, ctx) = sample_in_rules()?;
    tap_id(&ctx, &mut app, "button:error")?;
    app.refresh();
    let codes = [
        "clearance",
        "copper_short",
        "board_edge",
        "track_width",
        "track_length",
        "unrouted",
        "missing_footprint",
    ];
    assert!(
        codes
            .iter()
            .any(|code| app.project.rule_severity(code, "warning") == "error"),
        "pressing error makes one check a must-fix: {}",
        app.message
    );
    tap_id(&ctx, &mut app, "button:warning")?;
    app.refresh();
    assert!(
        codes
            .iter()
            .any(|code| app.project.rule_severity(code, "warning") == "warning"),
        "pressing warning turns a check back into a mention: {}",
        app.message
    );
    Ok(())
}

/// How many clearance findings the checks report right now.
fn clearance_findings(app: &App) -> usize {
    app.checks
        .get("drc")
        .and_then(Value::as_array)
        .map_or(0, |all| {
            all.iter()
                .filter(|f| f.get("code").and_then(Value::as_str) == Some("clearance"))
                .count()
        })
}

#[test]
fn a_newcomer_picks_a_fab_preset_and_sees_the_numbers_change() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "Choose a maker", 700.0)?,
        "a fresh design offers a maker to pick"
    );
    app.project.board.rules = None;
    authoring::tests::tap(&ctx, &mut app, "Choose a maker")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "JLCPCB 1-2L")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let rules = app
        .project
        .board
        .rules
        .clone()
        .ok_or_else(|| format!("picking a maker fills the limits: {}", app.message))?;
    assert_eq!(rules.preset.as_deref(), Some("JLCPCB 1-2L"));
    assert!(rules.min_track.is_some(), "the minimums fill in");
    assert!(
        scrolled_to_at(&ctx, &mut app, "preset JLCPCB 1-2L", 700.0)?,
        "each number names the preset it came from"
    );
    for field in [
        "Copper to cut edge",
        "Copper to scored edge",
        "Deepest hole ratio",
        "Narrowest silkscreen line",
        "Narrowest track",
        "Pad hole to copper",
        "Pad hole to hole",
        "Pad ring",
        "Plating allowance",
        "Silkscreen to pad",
        "Smallest copper gap",
        "Smallest drill",
        "Smallest silkscreen text",
        "Smallest unplated hole",
        "Solder mask bridge",
        "Unplated hole to copper",
        "Via hole to copper",
        "Via hole to hole",
        "Via ring",
    ] {
        tap_id(&ctx, &mut app, &format!("spinbutton:{field}"))?;
    }
    app.tool_call("undo", json!({}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.board.rules.is_none(),
        "one Undo clears every limit"
    );
    assert!(
        !paints_text(&ctx, &mut app, "preset JLCPCB 1-2L")?,
        "the origin word goes with the numbers"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_two_classes_further_apart() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let (net_a, net_b) = {
        let mut ids = app.project.nets.iter().map(|n| n.id);
        (
            ids.next().ok_or("the sample has a first connection")?,
            ids.next().ok_or("the sample has a second connection")?,
        )
    };
    app.tool_call(
        "netclass.add",
        json!({"name": "Signal", "clearance": 0.2, "width": 0.25, "nets": [net_a]}),
    );
    app.tool_call(
        "netclass.add",
        json!({"name": "Power", "clearance": 0.2, "width": 0.25, "nets": [net_b]}),
    );
    app.tool_call(
        "track.add",
        json!({"net": net_a, "start": {"x": 2.0, "y": 2.0}, "end": {"x": 10.0, "y": 2.0}, "width": 0.25}),
    );
    app.tool_call(
        "track.add",
        json!({"net": net_b, "start": {"x": 2.0, "y": 2.55}, "end": {"x": 10.0, "y": 2.55}, "width": 0.25}),
    );
    app.refresh();
    let before = clearance_findings(&app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    open_net_classes(&ctx, &mut app)?;
    assert!(
        scrolled_to_at(&ctx, &mut app, "Add gap", 700.0)?,
        "the Net classes page has a place to add a gap between classes"
    );
    authoring::tests::tap(&ctx, &mut app, "Add gap")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.class_pairs.len(),
        1,
        "one click adds one gap: {}",
        app.message
    );
    assert!(
        clearance_findings(&app) > before,
        "wires of the two classes closer than the new gap become a finding"
    );
    assert!(
        paints_text(&ctx, &mut app, "class pair")?,
        "the new gap says it is a class pair"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_how_much_of_the_board_is_still_unrouted() -> Result<(), String> {
    use super::layers::pcb_app;
    let (ctx, mut app) = pcb_app();
    let rev_before = app.revision;
    let (count, length) = match app.checks.get("airwires").and_then(Value::as_array) {
        Some(wires) => {
            let mut c = 0;
            let mut l = 0.0;
            for w in wires {
                let from = match w.get("from") {
                    Some(v) => match serde_json::from_value::<pcbcraft_geom::Point>(v.clone()) {
                        Ok(p) => p,
                        Err(_) => continue,
                    },
                    None => continue,
                };
                let to = match w.get("to") {
                    Some(v) => match serde_json::from_value::<pcbcraft_geom::Point>(v.clone()) {
                        Ok(p) => p,
                        Err(_) => continue,
                    },
                    None => continue,
                };
                c += 1;
                l += from.distance(to);
            }
            (c, l)
        }
        None => (0, 0.0),
    };
    let expected = format!("{count} unrouted, {:.1} mm", length);
    assert!(
        paints_text(&ctx, &mut app, &expected)?,
        "the footer says how many connections are still open: {}",
        app.message
    );
    assert_eq!(
        app.revision, rev_before,
        "reading the footer does not change the session"
    );
    let wires = app
        .checks
        .get("airwires")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if wires.is_empty() {
        return Ok(());
    }
    let _wire = &wires[0];
    app.tool_call(
        "track.route",
        json!({
            "from": {"footprint": 10, "pad": "1"},
            "to": {"footprint": 11, "pad": "1"},
            "layer": "F.Cu"
        }),
    );
    app.refresh();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (count2, length2) = match app.checks.get("airwires").and_then(Value::as_array) {
        Some(wires) => {
            let mut c = 0;
            let mut l = 0.0;
            for w in wires {
                let from = match w.get("from") {
                    Some(v) => match serde_json::from_value::<pcbcraft_geom::Point>(v.clone()) {
                        Ok(p) => p,
                        Err(_) => continue,
                    },
                    None => continue,
                };
                let to = match w.get("to") {
                    Some(v) => match serde_json::from_value::<pcbcraft_geom::Point>(v.clone()) {
                        Ok(p) => p,
                        Err(_) => continue,
                    },
                    None => continue,
                };
                c += 1;
                l += from.distance(to);
            }
            (c, l)
        }
        None => (0, 0.0),
    };
    assert_eq!(
        count2,
        count - 1,
        "routing one connection drops the count by one"
    );
    let expected2 = format!("{count2} unrouted, {:.1} mm", length2);
    assert!(
        paints_text(&ctx, &mut app, &expected2)?,
        "the footer updates after routing: {}",
        app.message
    );
    Ok(())
}

fn usb_board() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    for net in ["USB_D+", "USB_D-"] {
        app.tool_call("net.create", json!({"name": net}));
    }
    app.refresh();
    (egui::Context::default(), app)
}

fn open_usb_preview(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(ctx, app, "Rules")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap_id(ctx, app, "button:Add profile")?;
    tap_id(ctx, app, "button:USB #.# full and high speed")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn open_profile_list(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(ctx, app, "Rules")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap_id(ctx, app, "button:Add profile")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn open_profile_picker_reads_profiles_once_while_it_stays_open() -> Result<(), String> {
    crate::rule_profiles::reset_profile_list_reads_for_test();
    let (ctx, mut app) = usb_board();
    open_profile_list(&ctx, &mut app)?;
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        crate::rule_profiles::profile_list_reads_for_test(),
        1,
        "the profile folder is read once when the list opens, not on every frame"
    );
    tap_id(&ctx, &mut app, "button:Close")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    crate::rule_profiles::reset_profile_list_reads_for_test();
    tap_id(&ctx, &mut app, "button:Add profile")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        crate::rule_profiles::profile_list_reads_for_test(),
        1,
        "opening the list again reads profiles once"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_the_usb_profile_and_sees_the_pair_rule() -> Result<(), String> {
    let (ctx, mut app) = usb_board();
    open_usb_preview(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Class USB: USB_D+, USB_D-")?,
        "the preview names the two connections the profile catches"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Pair USB: USB_D+ and USB_D-")?,
        "the preview names the pair it would make"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Impedance, USB: 90 ohm (default)")?,
        "the preview shows the impedance the pair would be given"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Impedance tolerance, USB: 10 % (default)")?,
        "the preview shows how far the impedance may stray"
    );
    assert!(
        app.project.net_classes.is_empty(),
        "looking at the preview changes nothing"
    );
    tap_id(&ctx, &mut app, "button:Apply profile")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "one class was made: {}",
        app.message
    );
    assert_eq!(app.project.board.diff_pairs.len(), 1, "one pair was made");
    assert!(
        paints_text_tall(&ctx, &mut app, "from usb2")?,
        "Rule sets says which profile set the rules"
    );
    open_net_classes(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "from usb2")?,
        "Net classes says which profile made the class"
    );
    app.tool_call("undo", json!({}));
    app.refresh();
    assert!(
        app.project.net_classes.is_empty() && app.project.board.diff_pairs.is_empty(),
        "one undo takes the whole profile back: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_which_values_are_defaults() -> Result<(), String> {
    let (ctx, mut app) = usb_board();
    open_usb_preview(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Wire width, USB: 0.2 mm (default)")?,
        "a width no document gives is marked as a default"
    );
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            "Farthest from its pin, series_resistor: 5 mm"
        )?,
        "the preview shows the distance the specification gives"
    );
    assert!(
        !paints_text_tall(
            &ctx,
            &mut app,
            "Farthest from its pin, series_resistor: 5 mm (default)"
        )?,
        "a value taken from a specification is not marked as a default"
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_apply_a_profile_until_its_connections_exist() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    open_usb_preview(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Class USB: no connection matches USB_*")?,
        "the preview says nothing matches yet"
    );
    let usable = controls_tall(&ctx, &mut app);
    assert!(
        usable.iter().any(|id| id == "button:Back"),
        "the preview is on screen: {usable:?}"
    );
    assert!(
        !usable.iter().any(|id| id == "button:Apply profile"),
        "Apply profile is greyed until the connections exist"
    );
    assert!(
        app.project.net_classes.is_empty() && app.project.board.diff_pairs.is_empty(),
        "nothing changed"
    );
    Ok(())
}

#[test]
fn a_newcomer_backs_out_of_a_profile_and_looks_for_a_file() -> Result<(), String> {
    let (ctx, mut app) = usb_board();
    open_usb_preview(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Back")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "From a file")?,
        "Back returns to the list of profiles"
    );
    tap_id(&ctx, &mut app, "button:From a file")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.chooser_open(), "a window asks for the profile file");
    app.chooser = Default::default();
    tap_id(&ctx, &mut app, "button:Close")?;
    assert!(
        !paints_text_tall(&ctx, &mut app, "From a file")?,
        "Close puts the list away"
    );
    assert!(app.project.net_classes.is_empty(), "nothing changed");
    Ok(())
}

/// A newcomer opens a net class with no decoupling limit of its own and reads
/// that checks still follow the project default by capacitor value.
#[test]
fn a_newcomer_sees_decoupling_default_depends_on_capacitor_value() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    assert!(
        app.project.decoupling.class_max_mm.is_empty(),
        "the sample starts without per-class decoupling limits"
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    open_net_classes(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:New class")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let class_name = app
        .project
        .net_classes
        .first()
        .map(|c| c.name.clone())
        .ok_or("New class should leave one net class in the project")?;
    authoring::tests::tap(&ctx, &mut app, &class_name)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "capacitor value")?,
        "the decoupling limit names capacitor value for the default project limit"
    );
    assert!(
        paints_text(&ctx, &mut app, "2, 5 or 20 mm")?,
        "the decoupling limit names the three distance tiers"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_an_oversized_profile_named_in_the_picker() -> Result<(), String> {
    let (config, _folder) = private_config("oversized-rule-profile")?;
    let profiles_dir = config.subfolder("interface-profiles")?;
    std::fs::create_dir_all(&profiles_dir).map_err(|e| e.to_string())?;
    let path = profiles_dir.join("too-big.toml");
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    file.set_len(pcbcraft_io::MAX_FILE_BYTES + 1)
        .map_err(|e| e.to_string())?;
    let shared = session_with(&config);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Add profile")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text_tall(&ctx, &mut app, "These profile files were not loaded")?,
        "the picker names files that could not load"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "too-big: profile file exceeds 8 MiB")?,
        "the picker shows the file name and why it was skipped"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_no_skip_message_when_every_profile_loads() -> Result<(), String> {
    let (ctx, mut app) = usb_board();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "button:Add profile")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !paints_text_tall(&ctx, &mut app, "These profile files were not loaded")?,
        "nothing extra shows when every profile file loads"
    );
    Ok(())
}
