//! Read-only Snapmaker CNC artifacts: isolation, drill and outline G-code for a
//! `cnc_mill` machine profile.
//!
//! Context: each command takes a `profile_id` (a profile stored on the project, else a
//! built-in one) and a tool id from that profile's tool list, validates the numbers, calls
//! the writers in `crates/io/src/cam.rs` and `crates/io/src/cam_drill.rs`, and finishes the
//! text with `crates/io/src/snapmaker.rs`. Nothing here edits the project or its history.
//!
//! Local rules: every refusal is a plain sentence naming the value and its limit.
use super::*;
use pcbcraft_doc::MachineProfile;
use pcbcraft_io::{
    CamProfile, DrillMillTool, DrillOptions, DrillOrder, OutlineCompensation, OutlineOptions,
    ResolvedMillTool, Side, SnapmakerSettings, Spindle, Tabs, ToolChange, drill_mill_tool,
    resolve_mill_tool, snapmaker_drill_cam_profile,
};

const COMMANDS: [&str; 3] = [
    "cam.snapmaker_isolation",
    "cam.snapmaker_drill",
    "cam.snapmaker_outline",
];

/// True for the read-only Snapmaker artifact commands.
pub(super) fn handles(command: &str) -> bool {
    COMMANDS.contains(&command)
}

pub(super) fn commands() -> Vec<CommandSpec> {
    let common = json!({
        "profile_id":{"type":"string","minLength":1,"description":"a cnc_mill machine profile, stored on the project or built in"},
        "quick_swap":{"type":"boolean","default":false,"description":"the Quick Swap kit is fitted, so the Y work area is shorter"},
        "feed_mm_min":{"type":"number","exclusiveMinimum":0,"description":"cut feed overriding the profile tool"},
        "plunge_mm_min":{"type":"number","exclusiveMinimum":0,"description":"plunge feed overriding the profile tool"},
        "spindle_percent":{"type":"number","minimum":50,"maximum":100,"description":"spindle speed overriding the profile tool"}
    });
    let with = |extra: Value| {
        let mut props = common.clone();
        if let (Some(a), Some(b)) = (props.as_object_mut(), extra.as_object()) {
            for (k, v) in b {
                a.insert(k.clone(), v.clone());
            }
        }
        props
    };
    vec![
        CommandSpec {
            id: "cam.snapmaker_isolation",
            description: "Isolation milling G-code for one copper side as a Snapmaker CNC file with header, M3 P percent and bounds checked against the profile; changes nothing in the project",
            input_schema: schema(
                with(json!({
                    "tool_id":{"type":"string","minLength":1},
                    "side":{"type":"string","enum":["top","bottom"]},
                    "depth_mm":{"type":"number","exclusiveMinimum":0,"description":"cut depth below the copper top, at most the board thickness"},
                    "passes":{"type":"integer","minimum":1,"maximum":8,"default":1},
                    "overlap_pct":{"type":"integer","minimum":0,"maximum":90,"default":50}
                })),
                &["profile_id", "tool_id", "side", "depth_mm"],
            ),
        },
        CommandSpec {
            id: "cam.snapmaker_drill",
            description: "Drill G-code as one Snapmaker CNC file per drill bit, each with its own header and bounds; changes nothing in the project",
            input_schema: schema(
                with(json!({
                    "tool_ids":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"string","minLength":1},"description":"drill bits from the profile tool list"}
                })),
                &["profile_id", "tool_ids"],
            ),
        },
        CommandSpec {
            id: "cam.snapmaker_outline",
            description: "Board outline routing G-code with tabs as a Snapmaker CNC file; changes nothing in the project",
            input_schema: schema(
                with(json!({
                    "tool_id":{"type":"string","minLength":1},
                    "pass_depth_mm":{"type":"number","exclusiveMinimum":0,"default":0.5,"description":"depth per pass, at most the board thickness"},
                    "tabs":{"type":"integer","minimum":0,"maximum":16,"default":4}
                })),
                &["profile_id", "tool_id"],
            ),
        },
    ]
}

fn text<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or_else(|| format!("{key} must be a non-empty name"))
}

fn positive_number(params: &Value, key: &str) -> Result<Option<f64>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .map(Some)
            .ok_or_else(|| format!("{key} must be greater than zero")),
    }
}

fn outline_tabs(params: &Value) -> Result<u64, String> {
    const ERR: &str = "tabs must be 0 to 16";
    match params.get("tabs") {
        None | Some(Value::Null) => Ok(4),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| ERR.to_string())?;
            if !n.is_finite() || n < 0.0 || n > 16.0 || n.fract() != 0.0 {
                return Err(ERR.into());
            }
            Ok(n as u64)
        }
    }
}

fn lookup(p: &Project, params: &Value) -> Result<(MachineProfile, SnapmakerSettings), String> {
    let id = text(params, "profile_id")?;
    let profile = pcbcraft_io::resolve_machine_profile(&p.machine_profiles, &[], id)
        .map_err(|_| format!("no machine profile named {id}"))?;
    let quick = params
        .get("quick_swap")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let settings = pcbcraft_io::snapmaker_settings(&profile, quick)?;
    Ok((profile, settings))
}

fn percent_checked(percent: f64, s: &SnapmakerSettings) -> Result<u8, String> {
    if !percent.is_finite() {
        return Err("spindle percent must be a number".into());
    }
    pcbcraft_io::spindle_percent(Spindle::Percent(percent.round().clamp(0.0, 255.0) as u8), s)
}

/// Mill tool row for a Snapmaker artifact command, using shared helpers in `crates/io`.
fn mill_tool_for_artifact(
    profile: &MachineProfile,
    tool_id: &str,
    params: &Value,
) -> Result<ResolvedMillTool, String> {
    resolve_mill_tool(profile, tool_id, params)
}

/// Drill or outline tool row for a Snapmaker mill artifact, using shared helpers in `crates/io`.
fn mill_drill_tool_for_artifact(
    profile: &MachineProfile,
    resolved: &ResolvedMillTool,
    number: u8,
    settings: &SnapmakerSettings,
) -> Result<DrillMillTool, String> {
    drill_mill_tool(profile, resolved, number, Some(settings))
}

/// Drill and outline writer profile for a Snapmaker mill, using shared helpers in `crates/io`.
fn mill_snapmaker_drill_cam_profile(settings: &SnapmakerSettings) -> CamProfile {
    snapmaker_drill_cam_profile(settings)
}

fn files_json(files: Vec<(String, String)>, profile: &str) -> Value {
    let list: Vec<Value> = files
        .into_iter()
        .map(|(name, body)| json!({"name":name,"body":body}))
        .collect();
    json!({"profile_id":profile,"count":list.len(),"files":list})
}

/// Runs one Snapmaker artifact command.
///
/// Why: validation happens here, before any G-code is written, so a bad request leaves
/// the project and its history untouched.
///
/// # Rules
/// Cut depth may not pass the board thickness; feed and plunge must be positive; the
/// spindle percent must sit in the profile range (50 to 100 on the shipped profiles);
/// the tool must exist in the profile.
///
/// # Dependencies
/// `crates/io/src/snapmaker.rs`, `crates/io/src/cam.rs`, `crates/io/src/cam_drill.rs`.
///
/// # Do not
/// Mutate the project; this is a read command.
pub(super) fn run(p: &Project, command: &str, params: &Value) -> Result<Value, String> {
    let (profile, s) = lookup(p, params)?;
    match command {
        "cam.snapmaker_isolation" => {
            let resolved = mill_tool_for_artifact(&profile, text(params, "tool_id")?, params)?;
            let depth = positive_number(params, "depth_mm")?
                .ok_or_else(|| "depth_mm must be greater than zero".to_string())?;
            if depth > p.board.thickness {
                return Err(format!(
                    "cut depth {depth} mm is deeper than the {} mm board",
                    p.board.thickness
                ));
            }
            let side = match params.get("side").and_then(Value::as_str) {
                Some("top") => Side::Top,
                Some("bottom") => Side::Bottom,
                _ => return Err("side must be top or bottom".into()),
            };
            let passes = params.get("passes").and_then(Value::as_u64).unwrap_or(1);
            if !(1..=8).contains(&passes) {
                return Err("passes must be 1 to 8".into());
            }
            let overlap = params
                .get("overlap_pct")
                .and_then(Value::as_u64)
                .unwrap_or(50);
            let percent = percent_checked(resolved.spindle_percent, &s)?;
            let opts = pcbcraft_io::IsolationOptions {
                side,
                tool: pcbcraft_io::Tool {
                    diameter_mm: resolved.diameter_mm,
                    feed_mm_min: resolved.feed_mm_min,
                    plunge_mm_min: resolved.plunge_mm_min,
                    depth_mm: depth,
                    passes: passes as u8,
                    spindle: Spindle::Percent(percent),
                },
                overlap_pct: overlap.min(255) as u8,
                rubout: None,
                mirror_axis: pcbcraft_io::CamMirrorAxis::Y,
                alignment_holes: false,
            };
            let out =
                pcbcraft_io::isolation_gcode(p, &opts, &pcbcraft_io::snapmaker_cnc_profile(&s))?;
            Ok(files_json(
                pcbcraft_io::snapmaker_files(out.files, &s)?,
                &s.profile_id,
            ))
        }
        "cam.snapmaker_drill" => {
            let ids = params
                .get("tool_ids")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.len() <= 16)
                .ok_or_else(|| "tool_ids must list 1 to 16 drill bits".to_string())?;
            let mut tools = Vec::new();
            for (i, id) in ids.iter().enumerate() {
                let id = id
                    .as_str()
                    .ok_or_else(|| "tool_ids must be names".to_string())?;
                let resolved = mill_tool_for_artifact(&profile, id, params)?;
                percent_checked(resolved.spindle_percent, &s)?;
                tools.push(mill_drill_tool_for_artifact(
                    &profile,
                    &resolved,
                    (i + 1) as u8,
                    &s,
                )?);
            }
            let options = DrillOptions {
                tools,
                peck_mm: None,
                order: DrillOrder::Nearest,
                alignment_holes: vec![],
                tool_change: ToolChange::NewFile,
            };
            let files =
                pcbcraft_io::drill_gcode(p, &options, &mill_snapmaker_drill_cam_profile(&s))?;
            Ok(files_json(
                pcbcraft_io::snapmaker_files(files, &s)?,
                &s.profile_id,
            ))
        }
        _ => {
            let resolved = mill_tool_for_artifact(&profile, text(params, "tool_id")?, params)?;
            let pass = positive_number(params, "pass_depth_mm")?.unwrap_or(0.5);
            if pass > p.board.thickness {
                return Err(format!(
                    "pass depth {pass} mm is deeper than the {} mm board",
                    p.board.thickness
                ));
            }
            percent_checked(resolved.spindle_percent, &s)?;
            let tabs = outline_tabs(params)?;
            let options = OutlineOptions {
                tool: mill_drill_tool_for_artifact(&profile, &resolved, 1, &s)?,
                pass_depth_mm: pass,
                tabs: Tabs {
                    count: tabs as u8,
                    width_mm: 3.0,
                    height_mm: 0.6_f64.min(p.board.thickness),
                },
                compensation: OutlineCompensation::Outside,
                cutouts: false,
            };
            let text =
                pcbcraft_io::outline_gcode(p, &options, &mill_snapmaker_drill_cam_profile(&s))?;
            Ok(files_json(
                pcbcraft_io::snapmaker_files(vec![("board-outline.nc".into(), text)], &s)?,
                &s.profile_id,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_io::{
        CamMirrorAxis, DrillOptions, DrillOrder, IsolationOptions, OutlineCompensation,
        OutlineOptions, Tool, ToolChange, snapmaker_cnc_profile, snapmaker_files, spindle_percent,
    };

    fn session_with_track() -> Result<Session, Error> {
        let mut s = Session::default();
        let net = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("no net id".into()))?;
        s.execute(
            "track.add",
            json!({"net":net,"start":[5.0,5.0],"end":[15.0,5.0],"width":0.3,"layer":"F.Cu"}),
            None,
        )?;
        Ok(s)
    }

    fn first_file_body(out: &Value) -> Result<&str, Error> {
        out["result"]["files"][0]["body"]
            .as_str()
            .ok_or_else(|| Error::Invalid("no file".into()))
    }

    fn session_board_without_holes() -> Session {
        let mut s = Session::default();
        s.project.board.width = 40.0;
        s.project.board.height = 30.0;
        s.project.board.thickness = 1.6;
        s
    }

    fn drill_empty_board(s: &mut Session) -> Result<Value, Error> {
        s.execute(
            "cam.snapmaker_drill",
            json!({"profile_id": A350T, "tool_ids": ["drill-0.8"]}),
            None,
        )
    }

    fn returned_file_count(out: &Value) -> usize {
        out["result"]["files"]
            .as_array()
            .map(|files| files.len())
            .unwrap_or(0)
    }

    const A350T: &str = "snapmaker-2-a350t-200w-cnc";

    fn a350t_mill_fixture() -> Result<(MachineProfile, SnapmakerSettings, Value), Error> {
        let profile = pcbcraft_io::builtin_machine_profile(A350T).map_err(Error::Invalid)?;
        let settings = pcbcraft_io::snapmaker_settings(&profile, false).map_err(Error::Invalid)?;
        let params = json!({
            "profile_id": A350T,
            "tool_id": "iso-0.2",
            "feed_mm_min": 1200.0,
            "plunge_mm_min": 300.0,
            "spindle_percent": 75.0,
        });
        Ok((profile, settings, params))
    }

    fn mill_execute_params() -> Value {
        json!({
            "profile_id": A350T,
            "tool_id": "iso-0.2",
            "feed_mm_min": 1200.0,
            "plunge_mm_min": 300.0,
            "spindle_percent": 75.0,
        })
    }

    fn session_with_drill_hole() -> Result<Session, Error> {
        let mut s = session_with_track()?;
        s.execute(
            "board.hole_place",
            json!({"position": {"x": 10.0, "y": 10.0}, "diameter": 0.8}),
            None,
        )?;
        Ok(s)
    }

    fn files_from_execute(out: &Value) -> Result<Vec<(String, String)>, Error> {
        let files = out["result"]["files"]
            .as_array()
            .ok_or_else(|| Error::Invalid("no files array".into()))?;
        let mut list = Vec::with_capacity(files.len());
        for item in files {
            let name = item["name"]
                .as_str()
                .ok_or_else(|| Error::Invalid("file missing name".into()))?
                .to_string();
            let body = item["body"]
                .as_str()
                .ok_or_else(|| Error::Invalid("file missing body".into()))?
                .to_string();
            list.push((name, body));
        }
        list.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(list)
    }

    fn io_reference_isolation_files(
        p: &Project,
        params: &Value,
    ) -> Result<Vec<(String, String)>, String> {
        let id = text(params, "profile_id")?;
        let profile = pcbcraft_io::resolve_machine_profile(&p.machine_profiles, &[], id)
            .map_err(|_| format!("no machine profile named {id}"))?;
        let quick = params
            .get("quick_swap")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let settings = pcbcraft_io::snapmaker_settings(&profile, quick)?;
        let resolved = resolve_mill_tool(&profile, text(params, "tool_id")?, params)?;
        let depth = positive_number(params, "depth_mm")?
            .ok_or_else(|| "depth_mm must be greater than zero".to_string())?;
        let side = match params.get("side").and_then(Value::as_str) {
            Some("top") => Side::Top,
            Some("bottom") => Side::Bottom,
            _ => return Err("side must be top or bottom".into()),
        };
        let passes = params.get("passes").and_then(Value::as_u64).unwrap_or(1);
        let overlap = params
            .get("overlap_pct")
            .and_then(Value::as_u64)
            .unwrap_or(50);
        let percent = spindle_percent(
            Spindle::Percent(resolved.spindle_percent.round().clamp(0.0, 255.0) as u8),
            &settings,
        )?;
        let opts = IsolationOptions {
            side,
            tool: Tool {
                diameter_mm: resolved.diameter_mm,
                feed_mm_min: resolved.feed_mm_min,
                plunge_mm_min: resolved.plunge_mm_min,
                depth_mm: depth,
                passes: passes as u8,
                spindle: Spindle::Percent(percent),
            },
            overlap_pct: overlap.min(255) as u8,
            rubout: None,
            mirror_axis: CamMirrorAxis::Y,
            alignment_holes: false,
        };
        let out = pcbcraft_io::isolation_gcode(p, &opts, &snapmaker_cnc_profile(&settings))?;
        snapmaker_files(out.files, &settings)
    }

    fn io_reference_outline_files(
        p: &Project,
        params: &Value,
    ) -> Result<Vec<(String, String)>, String> {
        let id = text(params, "profile_id")?;
        let profile = pcbcraft_io::resolve_machine_profile(&p.machine_profiles, &[], id)
            .map_err(|_| format!("no machine profile named {id}"))?;
        let quick = params
            .get("quick_swap")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let settings = pcbcraft_io::snapmaker_settings(&profile, quick)?;
        let resolved = resolve_mill_tool(&profile, text(params, "tool_id")?, params)?;
        let pass = positive_number(params, "pass_depth_mm")?.unwrap_or(0.5);
        spindle_percent(
            Spindle::Percent(resolved.spindle_percent.round().clamp(0.0, 255.0) as u8),
            &settings,
        )?;
        let tabs = outline_tabs(params)?;
        let options = OutlineOptions {
            tool: drill_mill_tool(&profile, &resolved, 1, Some(&settings))?,
            pass_depth_mm: pass,
            tabs: Tabs {
                count: tabs as u8,
                width_mm: 3.0,
                height_mm: 0.6_f64.min(p.board.thickness),
            },
            compensation: OutlineCompensation::Outside,
            cutouts: false,
        };
        let text =
            pcbcraft_io::outline_gcode(p, &options, &snapmaker_drill_cam_profile(&settings))?;
        snapmaker_files(vec![("board-outline.nc".into(), text)], &settings)
    }

    fn io_reference_drill_files(
        p: &Project,
        params: &Value,
    ) -> Result<Vec<(String, String)>, String> {
        let id = text(params, "profile_id")?;
        let profile = pcbcraft_io::resolve_machine_profile(&p.machine_profiles, &[], id)
            .map_err(|_| format!("no machine profile named {id}"))?;
        let quick = params
            .get("quick_swap")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let settings = pcbcraft_io::snapmaker_settings(&profile, quick)?;
        let ids = params
            .get("tool_ids")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty() && a.len() <= 16)
            .ok_or_else(|| "tool_ids must list 1 to 16 drill bits".to_string())?;
        let mut tools = Vec::new();
        for (i, tool_id) in ids.iter().enumerate() {
            let tool_id = tool_id
                .as_str()
                .ok_or_else(|| "tool_ids must be names".to_string())?;
            let resolved = resolve_mill_tool(&profile, tool_id, params)?;
            spindle_percent(
                Spindle::Percent(resolved.spindle_percent.round().clamp(0.0, 255.0) as u8),
                &settings,
            )?;
            tools.push(drill_mill_tool(
                &profile,
                &resolved,
                (i + 1) as u8,
                Some(&settings),
            )?);
        }
        let options = DrillOptions {
            tools,
            peck_mm: None,
            order: DrillOrder::Nearest,
            alignment_holes: vec![],
            tool_change: ToolChange::NewFile,
        };
        let files = pcbcraft_io::drill_gcode(p, &options, &snapmaker_drill_cam_profile(&settings))?;
        snapmaker_files(files, &settings)
    }

    fn assert_snapmaker_files_match(
        engine: &[(String, String)],
        reference: &[(String, String)],
        label: &str,
    ) -> Result<(), Error> {
        if engine == reference {
            return Ok(());
        }
        Err(Error::Invalid(format!(
            "cam.{label} output must match io-built reference ({} vs {} file(s))",
            engine.len(),
            reference.len()
        )))
    }

    #[test]
    fn mill_drill_tool_for_artifact_matches_io_drill_mill_tool() -> Result<(), Error> {
        let (profile, settings, params) = a350t_mill_fixture()?;
        let id = params["tool_id"]
            .as_str()
            .ok_or_else(|| Error::Invalid("tool_id".into()))?;
        let resolved = resolve_mill_tool(&profile, id, &params).map_err(Error::Invalid)?;
        let engine = mill_drill_tool_for_artifact(&profile, &resolved, 1, &settings)
            .map_err(Error::Invalid)?;
        let reference =
            drill_mill_tool(&profile, &resolved, 1, Some(&settings)).map_err(Error::Invalid)?;
        if engine != reference {
            return Err(Error::Invalid(
                "engine drill tool row must match shared io drill_mill_tool".into(),
            ));
        }
        Ok(())
    }

    #[test]
    fn cam_snapmaker_isolation_execute_matches_io_reference() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let mut params = mill_execute_params();
        params["side"] = json!("top");
        params["depth_mm"] = json!(0.08);
        let out = s.execute("cam.snapmaker_isolation", params.clone(), None)?;
        let engine = files_from_execute(&out)?;
        let reference =
            io_reference_isolation_files(&s.project, &params).map_err(Error::Invalid)?;
        assert_snapmaker_files_match(&engine, &reference, "snapmaker_isolation")
    }

    #[test]
    fn cam_snapmaker_outline_execute_matches_io_reference() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let params = mill_execute_params();
        let out = s.execute("cam.snapmaker_outline", params.clone(), None)?;
        let engine = files_from_execute(&out)?;
        let reference = io_reference_outline_files(&s.project, &params).map_err(Error::Invalid)?;
        assert_snapmaker_files_match(&engine, &reference, "snapmaker_outline")
    }

    #[test]
    fn cam_snapmaker_drill_execute_matches_io_reference() -> Result<(), Error> {
        let mut s = session_with_drill_hole()?;
        let mut params = mill_execute_params();
        if let Some(o) = params.as_object_mut() {
            o.remove("tool_id");
            o.insert("tool_ids".into(), json!(["drill-0.8"]));
        }
        let out = s.execute("cam.snapmaker_drill", params.clone(), None)?;
        let engine = files_from_execute(&out)?;
        let reference = io_reference_drill_files(&s.project, &params).map_err(Error::Invalid)?;
        assert_snapmaker_files_match(&engine, &reference, "snapmaker_drill")
    }

    #[test]
    fn mill_tool_helpers_are_defined_only_in_io_snapmaker() -> Result<(), Error> {
        let engine_src = include_str!("snapmaker.rs");
        for needle in [
            concat!("fn pick_", "tool("),
            concat!("fn rpm_", "for("),
            concat!("fn mill_", "profile("),
        ] {
            if engine_src.contains(needle) {
                return Err(Error::Invalid(format!(
                    "engine snapmaker must not redefine {needle}"
                )));
            }
        }
        let io_src = include_str!("../../io/src/snapmaker.rs");
        for needle in [
            "pub fn resolve_mill_tool(",
            "pub fn mill_spindle_rpm(",
            "pub fn snapmaker_drill_cam_profile(",
        ] {
            if !io_src.contains(needle) {
                return Err(Error::Invalid(format!("io snapmaker missing {needle}")));
            }
        }
        Ok(())
    }

    #[test]
    fn cam_snapmaker_artifact_refuses_depth_past_board_thickness() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let thickness = s.project.board.thickness;
        let before = s.revision;
        let refused = s.execute(
            "cam.snapmaker_isolation",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","side":"top","depth_mm":thickness + 0.5}),
            None,
        );
        assert!(refused.is_err_and(|e| e.to_string().contains("deeper than")));
        assert_eq!(s.revision, before);
        Ok(())
    }

    #[test]
    fn cam_snapmaker_artifact_refuses_zero_feed() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let refused = s.execute(
            "cam.snapmaker_isolation",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","side":"top","depth_mm":0.08,"feed_mm_min":0.0}),
            None,
        );
        assert!(refused.is_err());
        Ok(())
    }

    #[test]
    fn cam_snapmaker_artifact_refuses_spindle_percent_40() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let refused = s.execute(
            "cam.snapmaker_isolation",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","side":"top","depth_mm":0.08,"spindle_percent":40.0}),
            None,
        );
        assert!(refused.is_err_and(|e| e.to_string().contains("50 to 100")));
        Ok(())
    }

    #[test]
    fn cam_snapmaker_artifact_refuses_unknown_tool_and_profile() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let tool = s.execute(
            "cam.snapmaker_isolation",
            json!({"profile_id":A350T,"tool_id":"nope","side":"top","depth_mm":0.08}),
            None,
        );
        assert!(tool.is_err_and(|e| e.to_string().contains("no tool named nope")));
        let profile = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":"missing","tool_id":"iso-0.2"}),
            None,
        );
        assert!(profile.is_err());
        Ok(())
    }

    #[test]
    fn refused_tab_values_return_error_without_file() -> Result<(), Error> {
        let mut s = Session::default();
        let before = s.revision;
        for tabs in [json!(4.5), json!(-1), json!("6")] {
            let refused = s.execute(
                "cam.snapmaker_outline",
                json!({"profile_id":A350T,"tool_id":"iso-0.2","tabs":tabs}),
                None,
            );
            assert!(refused.is_err_and(|e| e.to_string().contains("tabs must be 0 to 16")));
        }
        assert_eq!(s.revision, before);
        Ok(())
    }

    #[test]
    fn cam_snapmaker_drill_refuses_board_with_no_holes_returns_error_with_reason()
    -> Result<(), Error> {
        let mut s = session_board_without_holes();
        let before = s.revision;
        let refused = drill_empty_board(&mut s);
        let msg = refused
            .as_ref()
            .err()
            .map(|e| e.to_string())
            .ok_or_else(|| Error::Invalid("expected refusal".into()))?;
        assert!(msg.contains("no holes to drill"), "{msg}");
        assert!(!msg.contains("never starts the spindle"), "{msg}");
        assert_eq!(s.revision, before);
        Ok(())
    }

    #[test]
    fn cam_snapmaker_drill_refuses_board_with_no_holes_returns_no_files() -> Result<(), Error> {
        let mut s = session_board_without_holes();
        let refused = drill_empty_board(&mut s);
        let count = match &refused {
            Ok(out) => returned_file_count(out),
            Err(_) => 0,
        };
        assert_eq!(count, 0, "refusal must not include drill files");
        Ok(())
    }

    #[test]
    fn cam_snapmaker_drill_refuses_board_with_no_holes_fails_if_a_file_is_returned()
    -> Result<(), Error> {
        let mut s = session_board_without_holes();
        let refused = drill_empty_board(&mut s);
        if let Ok(out) = refused {
            let count = returned_file_count(&out);
            if count > 0 {
                return Err(Error::Invalid(format!(
                    "expected refusal, got {count} file(s)"
                )));
            }
            return Err(Error::Invalid("expected refusal, got success".into()));
        }
        Ok(())
    }

    #[test]
    fn missing_or_null_tabs_defaults_to_four_tabs() -> Result<(), Error> {
        let mut s = Session::default();
        let explicit = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","tabs":4}),
            None,
        )?;
        let missing = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":A350T,"tool_id":"iso-0.2"}),
            None,
        )?;
        let null_tabs = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","tabs":null}),
            None,
        )?;
        assert_eq!(first_file_body(&missing)?, first_file_body(&explicit)?);
        assert_eq!(first_file_body(&null_tabs)?, first_file_body(&explicit)?);
        Ok(())
    }

    #[test]
    fn whole_number_tabs_from_zero_to_sixteen_still_work() -> Result<(), Error> {
        let mut s = Session::default();
        let zero = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","tabs":0}),
            None,
        )?;
        let sixteen = s.execute(
            "cam.snapmaker_outline",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","tabs":16}),
            None,
        )?;
        let z_body = first_file_body(&zero)?;
        let s_body = first_file_body(&sixteen)?;
        assert_ne!(z_body, s_body);
        assert!(z_body.starts_with(";Header Start\n"));
        Ok(())
    }

    #[test]
    fn cam_snapmaker_isolation_returns_header_file_without_editing_history() -> Result<(), Error> {
        let mut s = session_with_track()?;
        let before = s.revision;
        let out = s.execute(
            "cam.snapmaker_isolation",
            json!({"profile_id":A350T,"tool_id":"iso-0.2","side":"top","depth_mm":0.08}),
            None,
        )?;
        assert_eq!(s.revision, before);
        let body = out["result"]["files"][0]["body"]
            .as_str()
            .ok_or_else(|| Error::Invalid("no file".into()))?;
        assert!(body.starts_with(";Header Start\n"));
        assert!(body.contains("M3 P100\n"));
        assert!(body.ends_with("M400\nM5\n"));
        Ok(())
    }
}
