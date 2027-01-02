use pcbcraft_doc::MAX_EMBEDDED_TOML;
use pcbcraft_engine::{Command, Error, Session, user_config::UserConfig};
use pcbcraft_io::{interface_profile_from_toml, interface_profile_to_toml};
use serde_json::{Value, json};
use std::path::PathBuf;

const LAB_TEST_PROFILE: &str = r#"
schema = 1

[profile]
id = "lab-test-bus"
name = "Lab test bus"
category = "test"
summary = "Minimal schema 1 profile for library command tests."

[record]
version = "1"
date = "2026-01-15"
source = "unit test fixture"

[[net_class]]
name = "Lab"
clearance = 0.2
width = 0.2
patterns = ["LAB_*"]
"#;

const TX_PAIR_PROFILE: &str = r#"
schema = 1

[profile]
id = "lab-test-tx-pair"
name = "Lab TX pair"
category = "test"
summary = "Differential pair with short leg names for prefix matching tests."

[[pair]]
name = "TX"
net_p = "TXP"
net_n = "TXN"
gap = 0.2
"#;

fn missing() -> Error {
    Error::Invalid("missing field".into())
}

#[test]
fn applying_usb2_creates_the_pair_and_class_in_one_undo_step() -> Result<(), Error> {
    let mut s = Session::default();
    let dp = s.execute("net.create", json!({"name":"USB_D+"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    let dn = s.execute("net.create", json!({"name":"USB_D-"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    let _ = s.execute("net.create", json!({"name":"GND"}), None)?;
    let _rev_before = s.revision;
    s.execute("rules.profile_apply", json!({"id":"usb2"}), None)?;
    assert_eq!(s.project.net_classes.len(), 1);
    assert_eq!(s.project.board.diff_pairs.len(), 1);
    assert_eq!(s.project.board.pair_rules.len(), 1);
    assert!(
        s.project.net_classes[0]
            .profile
            .as_deref()
            .is_some_and(|p| p == "usb2")
    );
    assert!(s.project.board.diff_pairs[0].profile.as_deref() == Some("usb2"));
    assert!(s.project.net_classes[0].nets.contains(&dp));
    assert!(s.project.net_classes[0].nets.contains(&dn));
    s.undo()?;
    assert!(s.project.net_classes.is_empty());
    assert!(s.project.board.diff_pairs.is_empty());
    Ok(())
}

#[test]
fn the_i2c_template_applies_to_prefixed_nets() -> Result<(), Error> {
    let mut s = Session::default();
    let sda = s.execute("net.create", json!({"name":"I2C_SDA"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    let scl = s.execute("net.create", json!({"name":"I2C_SCL"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    s.execute(
        "rules.profile_apply",
        json!({"id":"i2c","nets_override":["I2C_SDA","I2C_SCL"]}),
        None,
    )?;
    let class = s
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "I2C")
        .ok_or_else(|| Error::Invalid("I2C net class missing".into()))?;
    assert!(
        class.nets.contains(&sda) && class.nets.contains(&scl),
        "prefixed nets join the I2C class: {:?}",
        class.nets
    );
    Ok(())
}

#[test]
fn the_i2c_template_applies_to_prefixed_nets_without_nets_override() -> Result<(), Error> {
    let mut s = Session::default();
    let sda = s.execute("net.create", json!({"name":"I2C_SDA"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    let scl = s.execute("net.create", json!({"name":"I2C_SCL"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    s.execute("rules.profile_apply", json!({"id":"i2c"}), None)?;
    let class = s
        .project
        .net_classes
        .iter()
        .find(|c| c.name == "I2C")
        .ok_or_else(|| Error::Invalid("I2C net class missing".into()))?;
    assert!(
        class.nets.contains(&sda) && class.nets.contains(&scl),
        "prefixed nets join the I2C class without override: {:?}",
        class.nets
    );
    Ok(())
}

#[test]
fn applying_i2c_puts_sda_and_scl_in_one_class_in_one_undo_step() -> Result<(), Error> {
    let mut s = Session::default();
    let sda = s.execute("net.create", json!({"name":"SDA"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    let scl = s.execute("net.create", json!({"name":"SCL"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    s.execute("rules.profile_apply", json!({"id":"i2c"}), None)?;
    assert_eq!(s.project.net_classes.len(), 1);
    assert_eq!(s.project.net_classes[0].name, "I2C");
    let members = &s.project.net_classes[0].nets;
    assert!(members.contains(&sda) && members.contains(&scl));
    Ok(())
}

#[test]
fn dry_run_changes_nothing() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    let _rev = s.revision;
    let out = s.execute(
        "rules.profile_apply",
        json!({"id":"usb2","dry_run":true}),
        None,
    )?;
    assert_eq!(out["result"]["dry_run"], true);
    assert!(s.project.net_classes.is_empty());
    assert_eq!(s.project.board.diff_pairs.len(), 0);
    Ok(())
}

#[test]
fn unsupported_fields_are_reported_not_dropped() -> Result<(), Error> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported_profile.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| Error::Invalid(e.to_string()))?;
    let doc: toml::Value = toml::from_str(&text).map_err(|e| Error::Invalid(e.to_string()))?;
    assert!(doc.get("length_group").is_some());
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"A"}), None)?;
    s.execute("net.create", json!({"name":"B"}), None)?;
    let out = s.execute(
        "rules.profile_apply",
        json!({"path": path.to_string_lossy(),"dry_run":true}),
        None,
    )?;
    let unsupported = out["result"]["plan"]["unsupported"]
        .as_array()
        .ok_or_else(missing)?;
    assert!(!unsupported.is_empty());
    let joined: Vec<String> = unsupported
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    assert!(
        joined
            .iter()
            .any(|s| s.contains("length_group") || s == "length_group")
    );
    Ok(())
}

#[test]
fn profile_provenance_survives_save_and_load() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"SDA"}), None)?;
    s.execute("net.create", json!({"name":"SCL"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"i2c"}), None)?;
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let path = dir.path().join("t.pcbcraft");
    pcbcraft_io::save(&s.project, &path).map_err(Error::Invalid)?;
    let loaded = pcbcraft_io::load(&path).map_err(Error::Invalid)?;
    assert_eq!(
        loaded.net_classes[0].profile,
        s.project.net_classes[0].profile
    );
    Ok(())
}

#[test]
fn applying_twice_updates_values_without_duplicating_classes() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"SDA"}), None)?;
    s.execute("net.create", json!({"name":"SCL"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"i2c"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"i2c"}), None)?;
    assert_eq!(s.project.net_classes.len(), 1);
    Ok(())
}

#[test]
fn every_built_in_profile_toml_parses() {
    for builtin in pcbcraft_engine::profiles::BUILT_INS {
        let parsed = toml::from_str::<toml::Value>(builtin.toml);
        assert!(
            parsed.is_ok(),
            "{} must parse: {:?}",
            builtin.id,
            parsed.err()
        );
        let doc = parsed.unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
        assert!(
            matches!(doc["schema"].as_integer(), Some(1 | 2)),
            "{} must be schema 1 or 2",
            builtin.id
        );
        assert_eq!(doc["profile"]["id"].as_str(), Some(builtin.id));
    }
}

#[test]
fn value_source_fields_name_known_schema_keys() {
    let known: std::collections::BTreeSet<_> =
        pcbcraft_engine::profiles::known_value_source_fields()
            .iter()
            .copied()
            .collect();
    for builtin in pcbcraft_engine::profiles::BUILT_INS {
        let parsed = toml::from_str::<toml::Value>(builtin.toml);
        assert!(parsed.is_ok(), "{}", builtin.id);
        let doc = parsed.unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
        if let Some(rows) = doc.get("value_source").and_then(|v| v.as_array()) {
            for row in rows {
                let field = row["field"].as_str().unwrap_or("");
                assert!(
                    known.contains(field),
                    "{} value_source field {field}",
                    builtin.id
                );
            }
        }
    }
}

#[test]
fn manifest_source_slugs_exist() {
    let manifest = include_str!("../profiles/manifest.jsonl");
    let slugs: std::collections::BTreeSet<String> = manifest
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| v["slug"].as_str().map(str::to_string))
        })
        .collect();
    for builtin in pcbcraft_engine::profiles::BUILT_INS {
        assert!(
            slugs.contains(builtin.id),
            "manifest missing slug {}",
            builtin.id
        );
    }
}

#[test]
fn profile_list_includes_component_kinds() -> Result<(), Error> {
    let mut s = Session::default();
    let out = s.execute("rules.profile_list", json!({}), None)?;
    let ids: Vec<&str> = out["result"]["profiles"]
        .as_array()
        .ok_or_else(missing)?
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert!(ids.contains(&"component-kinds"));
    Ok(())
}

#[test]
fn profile_list_includes_usb2() -> Result<(), Error> {
    let mut s = Session::default();
    let out = s.execute("rules.profile_list", json!({}), None)?;
    let profiles = out["result"]["profiles"].as_array().ok_or_else(missing)?;
    assert!(profiles.iter().any(|p| p["id"] == "usb2"));
    Ok(())
}

#[test]
fn manifest_lists_every_built_in_profile() {
    let manifest = include_str!("../profiles/manifest.jsonl");
    let manifest_slugs: std::collections::BTreeSet<String> = manifest
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let v = serde_json::from_str::<serde_json::Value>(line).ok()?;
            if v["topic"].as_str() == Some("netrules") {
                v["slug"].as_str().map(str::to_owned)
            } else {
                None
            }
        })
        .collect();
    for builtin in pcbcraft_engine::profiles::BUILT_INS {
        assert!(
            manifest_slugs.contains(builtin.id),
            "manifest.jsonl missing {}",
            builtin.id
        );
    }
}

#[test]
fn class_pattern_matches_glob_oracle() {
    use pcbcraft_engine::profiles::class_pattern_matches;
    let cases: &[(&str, &str, bool)] = &[
        ("USB_*", "USB_D+", true),
        ("USB_*", "I2C_SDA", false),
        ("?", "A", true),
        ("?", "AB", false),
        ("N??", "N12", true),
        ("N??", "N123", false),
        ("*GND*", "VCC_GND", true),
        ("*", "", true),
        ("", "", true),
        ("exact", "exact", true),
        ("exact", "exactx", false),
    ];
    for (pattern, name, want) in cases {
        assert_eq!(
            class_pattern_matches(pattern, name),
            *want,
            "pattern {pattern:?} name {name:?}"
        );
    }
}

#[test]
fn batch_profile_apply_is_one_undo_step() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"SDA"}), None)?;
    s.execute("net.create", json!({"name":"SCL"}), None)?;
    let _rev = s.revision;
    s.batch(
        &[Command {
            command: "rules.profile_apply".into(),
            params: json!({"id":"i2c"}),
        }],
        None,
    )?;
    assert!(!s.project.net_classes.is_empty());
    s.undo()?;
    assert!(s.project.net_classes.is_empty());
    Ok(())
}

#[test]
fn a_newcomer_applies_a_usb_profile_to_their_design() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    let out = s.execute("rules.profile_apply", json!({"id":"usb2"}), None)?;
    assert_eq!(out["result"]["applied"], true);
    let pair = &s.project.board.diff_pairs[0];
    assert_eq!(pair.name, "USB");
    assert_eq!(pair.target_impedance, Some(90.0));
    assert_eq!(
        pair.skew_limit_ps,
        Some(50.0),
        "usb2 bus skew lands without a limits override"
    );
    assert_eq!(s.project.net_classes.len(), 1);
    assert_eq!(s.project.net_classes[0].name, "USB");
    Ok(())
}

#[test]
fn profile_apply_limits_override_is_one_undo_step() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    s.batch(
        &[Command {
            command: "rules.profile_apply".into(),
            params: json!({
                "id":"usb2",
                "limits":{"impedance_ohm":88.0,"skew_budget_ps":12.0,"max_stub_mm":2.0,"max_vias":4,"reference_plane":"recommended"}
            }),
        }],
        None,
    )?;
    let pair = &s.project.board.diff_pairs[0];
    assert_eq!(pair.target_impedance, Some(88.0));
    assert_eq!(pair.skew_limit_ps, Some(12.0));
    assert_eq!(s.project.net_classes[0].max_stub, Some(2.0));
    assert_eq!(s.project.net_classes[0].max_vias, Some(4));
    let embedded = s
        .project
        .library
        .interface_profiles
        .iter()
        .find(|e| e.id == "usb2")
        .ok_or_else(missing)?;
    assert!(embedded.toml.contains("reference_plane = \"recommended\""));
    s.undo()?;
    assert!(s.project.net_classes.is_empty());
    assert!(s.project.board.diff_pairs.is_empty());
    assert!(
        s.project
            .library
            .interface_profiles
            .iter()
            .all(|e| e.id != "usb2"),
        "undo drops the embedded profile copy"
    );
    Ok(())
}

#[test]
fn prefixed_nets_and_nets_override_show_pair_in_preview() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": TX_PAIR_PROFILE}), None)?;
    s.execute("net.create", json!({"name":"BUS_TXP"}), None)?;
    s.execute("net.create", json!({"name":"BUS_TXN"}), None)?;
    let plan = s.profile_preview(&json!({
        "id": "lab-test-tx-pair",
        "nets_override": ["BUS_TXP", "BUS_TXN"],
    }))?;
    let pairs = plan["pairs"].as_array().ok_or_else(missing)?;
    assert_eq!(
        pairs.len(),
        1,
        "prefixed board nets still preview the TX differential pair"
    );
    assert!(
        pairs[0]["missing"].as_array().is_some_and(|m| m.is_empty()),
        "both prefixed legs resolve on the board"
    );
    Ok(())
}

#[test]
fn prefixed_nets_and_nets_override_create_pair_on_apply() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": TX_PAIR_PROFILE}), None)?;
    s.execute("net.create", json!({"name":"BUS_TXP"}), None)?;
    s.execute("net.create", json!({"name":"BUS_TXN"}), None)?;
    s.execute(
        "rules.profile_apply",
        json!({
            "id": "lab-test-tx-pair",
            "nets_override": ["BUS_TXP", "BUS_TXN"],
        }),
        None,
    )?;
    assert_eq!(
        s.project.board.diff_pairs.len(),
        1,
        "apply must create the pair when legs match prefixed net names"
    );
    let txp = s
        .project
        .nets
        .iter()
        .find(|n| n.name == "BUS_TXP")
        .ok_or_else(missing)?
        .id;
    let txn = s
        .project
        .nets
        .iter()
        .find(|n| n.name == "BUS_TXN")
        .ok_or_else(missing)?
        .id;
    let pair = &s.project.board.diff_pairs[0];
    assert_eq!(pair.net_p, txp);
    assert_eq!(pair.net_n, txn);
    Ok(())
}

#[test]
fn profile_preview_lists_usb_dp_pair_when_only_aliases_exist() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_DP"}), None)?;
    s.execute("net.create", json!({"name":"USB_DM"}), None)?;
    let plan = s.profile_preview(&json!({
        "id": "usb2",
        "nets_override": ["USB_DP", "USB_DM"],
    }))?;
    let pairs = plan["pairs"].as_array().ok_or_else(missing)?;
    assert_eq!(pairs.len(), 1, "alias names still preview the USB pair");
    assert!(
        pairs[0]["missing"].as_array().is_some_and(|m| m.is_empty()),
        "both alias legs exist on the board"
    );
    Ok(())
}

#[test]
fn profile_apply_resolves_usb_dp_alias_names() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_DP"}), None)?;
    s.execute("net.create", json!({"name":"USB_DM"}), None)?;
    s.execute(
        "rules.profile_apply",
        json!({"id":"usb2","nets_override":["USB_DP","USB_DM"]}),
        None,
    )?;
    assert_eq!(s.project.board.diff_pairs.len(), 1);
    Ok(())
}

#[test]
fn profile_apply_uses_canonical_usb_legs_when_pcie_d_plus_is_also_in_scope() -> Result<(), Error> {
    let mut s = Session::default();
    for name in ["PCIE_D+", "USB_D+", "USB_D-"] {
        s.execute("net.create", json!({"name": name}), None)?;
    }
    s.execute(
        "rules.profile_apply",
        json!({
            "id": "usb2",
            "nets_override": ["PCIE_D+", "USB_D+", "USB_D-"],
        }),
        None,
    )?;
    assert_eq!(s.project.board.diff_pairs.len(), 1);
    let dp = s
        .project
        .nets
        .iter()
        .find(|n| n.name == "USB_D+")
        .ok_or_else(missing)?
        .id;
    let dn = s
        .project
        .nets
        .iter()
        .find(|n| n.name == "USB_D-")
        .ok_or_else(missing)?
        .id;
    let pair = &s.project.board.diff_pairs[0];
    assert_eq!(pair.net_p, dp);
    assert_eq!(pair.net_n, dn);
    Ok(())
}

#[test]
fn profile_apply_rejects_pcie_tx_dp_with_usb_dm_without_canonical_usb_legs() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"PCIE_TX_DP"}), None)?;
    s.execute("net.create", json!({"name":"USB_DM"}), None)?;
    let err = match s.execute(
        "rules.profile_apply",
        json!({
            "id": "usb2",
            "nets_override": ["PCIE_TX_DP", "USB_DM"],
        }),
        None,
    ) {
        Ok(_) => {
            return Err(Error::Invalid(
                "PCIE_TX_DP must not stand in for the USB_D+ profile leg".into(),
            ));
        }
        Err(e) => e,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("pair needs net USB_D+"),
        "missing canonical leg error was: {msg}"
    );
    assert_eq!(s.project.board.diff_pairs.len(), 0);
    Ok(())
}

#[test]
fn profile_apply_rejects_pcie_d_plus_with_usb_d_minus_without_usb_d_plus() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"PCIE_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    let err = match s.execute(
        "rules.profile_apply",
        json!({
            "id": "usb2",
            "nets_override": ["PCIE_D+", "USB_D-"],
        }),
        None,
    ) {
        Ok(_) => {
            return Err(Error::Invalid(
                "PCIE_D+ must not stand in for the USB_D+ profile leg".into(),
            ));
        }
        Err(e) => e,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("pair needs net USB_D+"),
        "missing canonical leg error was: {msg}"
    );
    assert_eq!(s.project.board.diff_pairs.len(), 0);
    Ok(())
}

#[test]
fn profile_apply_with_override_skips_pair_when_one_leg_missing() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute(
        "rules.profile_apply",
        json!({"id":"usb2","nets_override":["USB_D+"]}),
        None,
    )?;
    assert_eq!(s.project.net_classes.len(), 1);
    assert!(s.project.board.diff_pairs.is_empty());
    assert!(
        s.project.board.pair_rules.is_empty(),
        "pair clearance rules stay off when one leg is out of scope"
    );
    Ok(())
}

#[test]
fn profile_apply_limits_can_clear_stub_and_embed_edge_rate_band() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    s.batch(
        &[Command {
            command: "rules.profile_apply".into(),
            params: json!({
                "id":"usb2",
                "limits":{"max_stub_mm":3.0,"edge_rate_band":"full_speed"}
            }),
        }],
        None,
    )?;
    assert_eq!(s.project.net_classes[0].max_stub, Some(3.0));
    s.batch(
        &[Command {
            command: "rules.profile_apply".into(),
            params: json!({
                "id":"usb2",
                "limits":{"max_stub_mm":0.0}
            }),
        }],
        None,
    )?;
    assert_eq!(s.project.net_classes[0].max_stub, None);
    let embedded = s
        .project
        .library
        .interface_profiles
        .iter()
        .find(|e| e.id == "usb2")
        .ok_or_else(missing)?;
    assert!(embedded.toml.contains("edge_rate_band = \"full_speed\""));
    Ok(())
}

#[test]
fn can_profile_applies_bus_impedance_to_the_class() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"CAN_H"}), None)?;
    s.execute("net.create", json!({"name":"CAN_L"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"can"}), None)?;
    assert_eq!(s.project.net_classes[0].target_impedance, Some(120.0));
    Ok(())
}

#[test]
fn profile_apply_usb2_adds_usb_class_companions_and_pair() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("net.create", json!({"name":"USB_D+"}), None)?;
    s.execute("net.create", json!({"name":"USB_D-"}), None)?;
    let out = s.execute("rules.profile_apply", json!({"id":"usb2"}), None)?;
    let plan = &out["result"]["plan"];
    let companions = plan["companions"].as_array().ok_or_else(missing)?;
    let roles: Vec<&str> = companions
        .iter()
        .filter_map(|c| c["role"].as_str())
        .collect();
    assert!(roles.contains(&"series_resistor"));
    assert!(roles.contains(&"esd"));
    assert!(out["result"]["applied"].as_bool().unwrap_or(false));
    assert_eq!(s.project.net_classes.len(), 1);
    assert_eq!(s.project.net_classes[0].name, "USB");
    assert_eq!(s.project.board.diff_pairs.len(), 1);
    assert_eq!(s.project.board.diff_pairs[0].target_impedance, Some(90.0));
    Ok(())
}

#[test]
fn an_added_collection_is_listed_with_its_origin() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": LAB_TEST_PROFILE}), None)?;
    let out = s.execute("rules.profile_list", json!({}), None)?;
    let row = out["result"]["profiles"]
        .as_array()
        .ok_or_else(missing)?
        .iter()
        .find(|p| p["id"] == "lab-test-bus")
        .ok_or_else(missing)?;
    assert_eq!(row["origin"].as_str(), Some("project"));
    assert_eq!(row["kind"].as_str(), Some("interface_profile"));
    assert_eq!(row["source"].as_str(), Some("unit test fixture"));
    assert_eq!(row["date"].as_str(), Some("2026-01-15"));
    assert_eq!(row["counts"]["net_class"].as_u64(), Some(1));
    Ok(())
}

#[test]
fn a_built_in_collection_cannot_be_removed() -> Result<(), Error> {
    let mut s = Session::default();
    let err = match s.execute("rules.profile_remove", json!({"id": "usb2"}), None) {
        Ok(_) => return Err(Error::Invalid("usb2 remove should fail".into())),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("built in"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn removing_a_used_collection_without_confirm_is_refused() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": LAB_TEST_PROFILE}), None)?;
    s.execute("net.create", json!({"name":"LAB_CLK"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"lab-test-bus"}), None)?;
    let err = match s.execute("rules.profile_remove", json!({"id":"lab-test-bus"}), None) {
        Ok(_) => return Err(Error::Invalid("remove without confirm should fail".into())),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("confirm"),
        "unexpected error: {err}"
    );
    assert_eq!(s.project.library.interface_profiles.len(), 1);
    Ok(())
}

#[test]
fn removing_a_used_collection_keeps_the_applied_rules() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": LAB_TEST_PROFILE}), None)?;
    s.execute("net.create", json!({"name":"LAB_CLK"}), None)?;
    s.execute("rules.profile_apply", json!({"id":"lab-test-bus"}), None)?;
    assert_eq!(s.project.net_classes.len(), 1);
    s.execute(
        "rules.profile_remove",
        json!({"id":"lab-test-bus","confirm":true}),
        None,
    )?;
    assert!(
        s.project
            .library
            .interface_profiles
            .iter()
            .all(|e| e.id != "lab-test-bus")
    );
    assert_eq!(s.project.net_classes.len(), 1);
    assert!(
        s.project.net_classes[0]
            .profile
            .as_deref()
            .is_some_and(|p| p == "lab-test-bus")
    );
    Ok(())
}

#[test]
fn adding_a_builtin_collection_is_refused() -> Result<(), Error> {
    let mut s = Session::default();
    let text = include_str!("../profiles/usb2.toml");
    let err = match s.execute("rules.profile_add", json!({"toml": text}), None) {
        Ok(_) => return Err(Error::Invalid("builtin add should fail".into())),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("built in"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn adding_a_duplicate_collection_is_refused() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute("rules.profile_add", json!({"toml": LAB_TEST_PROFILE}), None)?;
    let err = match s.execute("rules.profile_add", json!({"toml": LAB_TEST_PROFILE}), None) {
        Ok(_) => return Err(Error::Invalid("duplicate add should fail".into())),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("already"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn profile_add_stated_limit_matches_library_validation() -> Result<(), Error> {
    let spec = pcbcraft_engine::commands()
        .into_iter()
        .find(|c| c.id == "rules.profile_add")
        .ok_or_else(|| Error::Invalid("rules.profile_add missing from catalog".into()))?;
    let max = spec.input_schema["properties"]["toml"]["maxLength"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("toml maxLength missing from schema".into()))?;
    if max as usize != MAX_EMBEDDED_TOML {
        return Err(Error::Invalid(format!(
            "schema maxLength {max} does not match MAX_EMBEDDED_TOML {MAX_EMBEDDED_TOML}"
        )));
    }
    Ok(())
}

#[test]
fn oversized_profile_add_text_is_refused_before_parse() -> Result<(), Error> {
    let mut s = Session::default();
    let before = s.project.library.interface_profiles.len();
    let huge = "x".repeat(MAX_EMBEDDED_TOML + 1);
    let err = match s.execute("rules.profile_add", json!({"toml": huge}), None) {
        Ok(_) => return Err(Error::Invalid("oversized profile should fail".into())),
        Err(e) => e,
    };
    let msg = err.to_string();
    assert!(
        msg.contains(&MAX_EMBEDDED_TOML.to_string()),
        "unexpected error: {msg}"
    );
    assert_eq!(s.project.library.interface_profiles.len(), before);
    Ok(())
}

#[test]
fn a_bad_file_changes_nothing() -> Result<(), Error> {
    let mut s = Session::default();
    let before = s.project.library.interface_profiles.clone();
    let bad = "not valid toml [[[";
    let err = match s.execute("rules.profile_add", json!({"toml": bad}), None) {
        Ok(_) => return Err(Error::Invalid("bad profile should fail".into())),
        Err(e) => e,
    };
    assert!(!err.to_string().is_empty());
    assert_eq!(s.project.library.interface_profiles, before);
    Ok(())
}

#[test]
fn profile_record_fields_round_trip_through_toml() -> Result<(), Error> {
    let doc = interface_profile_from_toml(LAB_TEST_PROFILE).map_err(Error::Invalid)?;
    let record = doc.record.as_ref().ok_or_else(missing)?;
    assert_eq!(record.version.as_deref(), Some("1"));
    assert_eq!(record.date.as_deref(), Some("2026-01-15"));
    let text = interface_profile_to_toml(&doc).map_err(Error::Invalid)?;
    let again = interface_profile_from_toml(&text).map_err(Error::Invalid)?;
    assert_eq!(again.record, doc.record);
    Ok(())
}

#[test]
fn every_listed_profile_resolves_by_its_id() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profile-list-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let usb2 = include_str!("../profiles/usb2.toml");
    let text = LAB_TEST_PROFILE;
    std::fs::write(profiles.join("dup-a.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("dup-b.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("i2c.toml"), "not valid toml [[[")
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let usb2_custom = usb2.replace("id = \"usb2\"", "id = \"usb2-custom\"");
    std::fs::write(profiles.join("usb2.toml"), usb2_custom)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let out = session.execute("rules.profile_list", json!({}), None)?;
    let omitted = out["result"]["duplicate_ids"]
        .as_array()
        .ok_or_else(missing)?;
    assert!(
        omitted.iter().any(|id| id == "lab-test-bus"),
        "duplicate lab-test-bus should be reported: {omitted:?}"
    );
    assert!(
        omitted.iter().any(|id| id == "i2c"),
        "broken i2c.toml should be reported: {omitted:?}"
    );
    let listed = out["result"]["profiles"].as_array().ok_or_else(missing)?;
    assert!(
        !listed.iter().any(|row| row["id"] == "lab-test-bus"),
        "duplicate user ids must not appear in the profile list"
    );
    assert!(
        !listed.iter().any(|row| row["id"] == "i2c"),
        "a broken i2c.toml must not leave a listed built-in i2c"
    );
    for row in listed {
        let id = row["id"].as_str().ok_or_else(missing)?;
        let read = session.execute("rules.profile_read", json!({"id": id}), None)?;
        assert_eq!(
            read["result"]["id"].as_str(),
            Some(id),
            "listed id {id} should read back"
        );
    }
    let builtin_usb2 = session.execute("rules.profile_read", json!({"id": "usb2"}), None)?;
    assert_eq!(
        builtin_usb2["result"]["origin"].as_str(),
        Some("builtin"),
        "usb2.toml declaring another id must not shadow the built-in usb2 row"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn detects_profile_size_limit_via_io_typed_error_or_constant() -> Result<(), Error> {
    assert!(pcbcraft_io::is_read_text_size_limit(
        pcbcraft_io::READ_TEXT_SIZE_LIMIT_MESSAGE
    ));
    assert!(!pcbcraft_io::is_read_text_size_limit("read failed"));
    Ok(())
}

#[test]
fn profiles_rs_does_not_compare_io_size_limit_wording() -> Result<(), Error> {
    let src = include_str!("../src/profiles.rs");
    assert!(
        !src.contains("project exceeds 8 MiB"),
        "profiles.rs must detect size limits through the io crate, not message text"
    );
    Ok(())
}

#[test]
fn oversized_profile_reports_profile_file_exceeds_8_mib() -> Result<(), Error> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profiles-oversize-msg-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let path = profiles.join("huge.toml");
    let mut file = std::fs::File::create(&path).map_err(|e| Error::Invalid(e.to_string()))?;
    file.set_len(pcbcraft_io::MAX_FILE_BYTES + 1)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    file.write_all(b"#")
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let out = session.execute("rules.profile_list", json!({}), None)?;
    let skipped = out["result"]["skipped"].as_array().ok_or_else(missing)?;
    let note = skipped
        .iter()
        .filter_map(Value::as_str)
        .find(|line| line.contains("huge"))
        .ok_or_else(|| Error::Invalid("expected skip note for huge profile".into()))?;
    assert!(
        note.contains("profile file exceeds 8 MiB"),
        "note should use profile wording: {note}"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn oversized_profile_skip_does_not_mask_utf8_read_errors() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profiles-utf8-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("utf8-bad.toml"), [0xff, 0xfe])
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let out = session.execute("rules.profile_list", json!({}), None)?;
    let skipped = out["result"]["skipped"].as_array().ok_or_else(missing)?;
    let note = skipped
        .iter()
        .filter_map(Value::as_str)
        .find(|line| line.contains("utf8-bad"))
        .ok_or_else(|| Error::Invalid("expected skip note for invalid utf8 profile".into()))?;
    assert!(
        !note.contains("profile file exceeds 8 MiB"),
        "utf8 failure must not use the profile size message: {note}"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_list_skips_an_oversized_user_file_with_a_message() -> Result<(), Error> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profiles-oversize-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let path = profiles.join("too-big.toml");
    let mut file = std::fs::File::create(&path).map_err(|e| Error::Invalid(e.to_string()))?;
    file.set_len(pcbcraft_io::MAX_FILE_BYTES + 1)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    file.write_all(b"#")
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let out = session.execute("rules.profile_list", json!({}), None)?;
    let skipped = out["result"]["skipped"].as_array().ok_or_else(missing)?;
    let note = skipped
        .iter()
        .filter_map(Value::as_str)
        .find(|line| line.contains("too-big") && line.contains("exceeds 8 MiB"))
        .ok_or_else(|| Error::Invalid("expected skip note for oversized profile".into()))?;
    assert!(note.starts_with("too-big:"), "note: {note}");
    let listed = out["result"]["profiles"]
        .as_array()
        .ok_or_else(missing)?
        .iter()
        .any(|row| row["id"].as_str() == Some("too-big"));
    assert!(!listed, "oversized profile must not be listed");
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_read_refuses_a_duplicated_user_profile_id() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profile-read-dup-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let text = LAB_TEST_PROFILE;
    std::fs::write(profiles.join("a.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("b.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let err = match session.execute("rules.profile_read", json!({"id": "lab-test-bus"}), None) {
        Ok(_) => {
            return Err(Error::Invalid(
                "duplicate id should fail profile_read".into(),
            ));
        }
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("duplicate user profile"),
        "unexpected error: {err}"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_read_refuses_a_user_file_named_by_id_when_it_does_not_parse() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profile-bad-stem-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("usb2.toml"), "not valid toml [[[")
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    match session.execute("rules.profile_read", json!({"id": "usb2"}), None) {
        Ok(out) => {
            let origin = out["result"]["origin"].as_str().ok_or_else(missing)?;
            return Err(Error::Invalid(format!(
                "bad user file should not fall back to builtin (origin {origin})"
            )));
        }
        Err(e) => {
            assert!(
                e.to_string().contains("parse user profile"),
                "unexpected error: {e}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_list_reports_duplicate_user_profile_ids() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profile-dup-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let text = LAB_TEST_PROFILE;
    std::fs::write(profiles.join("a.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("b.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let out = session.execute("rules.profile_list", json!({}), None)?;
    let dupes = out["result"]["duplicate_ids"]
        .as_array()
        .ok_or_else(missing)?;
    assert!(
        dupes.iter().any(|id| id == "lab-test-bus"),
        "duplicate id should be reported: {dupes:?}"
    );
    let listed = out["result"]["profiles"].as_array().ok_or_else(missing)?;
    assert!(
        !listed
            .iter()
            .any(|row| row["id"] == "lab-test-bus" && row["origin"] == "user"),
        "ambiguous user profiles should not be listed"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_read_resolves_a_user_file_when_the_file_name_differs_from_its_id() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profile-stem-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(profiles.join("custom-name.toml"), LAB_TEST_PROFILE)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let list = session.execute("rules.profile_list", json!({}), None)?;
    let row = list["result"]["profiles"]
        .as_array()
        .ok_or_else(missing)?
        .iter()
        .find(|p| p["id"] == "lab-test-bus")
        .ok_or_else(missing)?;
    assert_eq!(row["origin"].as_str(), Some("user"));
    let read = session.execute("rules.profile_read", json!({"id": "lab-test-bus"}), None)?;
    assert_eq!(read["result"]["origin"].as_str(), Some("user"));
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_read_loads_a_user_file_from_the_session_folder() -> Result<(), Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "pcbcraft-profiles-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let profiles = base.join("pcbcraft").join("interface-profiles");
    std::fs::create_dir_all(&profiles).map_err(|e| Error::Invalid(e.to_string()))?;
    let text = include_str!("../profiles/usb2.toml");
    std::fs::write(profiles.join("usb2.toml"), text).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut session = Session::default();
    session.config = UserConfig::in_folder(base.join("pcbcraft"));
    let preview = session.profile_preview(&json!({"id": "usb2"}))?;
    assert_eq!(
        preview["origin"].as_str(),
        Some("user"),
        "the profile came from the session folder"
    );
    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn profile_apply_doc_says_suffix_matching_without_net_list() {
    let spec = pcbcraft_engine::commands()
        .into_iter()
        .find(|c| c.id == "rules.profile_apply");
    assert!(spec.is_some(), "rules.profile_apply should be listed");
    let desc = spec.map(|c| c.description).unwrap_or("");
    assert!(
        desc.contains("Without a net list")
            && desc.contains("ends with _ plus")
            && desc.contains("profile class net name"),
        "rules.profile_apply description should document suffix net matching: {desc}"
    );
}

#[test]
fn nets_override_doc_says_list_limits_matching() {
    let all = pcbcraft_engine::commands();
    let phrase = "limit matching and assignment to only the nets named in this list";
    for id in ["rules.profile_apply", "rules.profile_read"] {
        let spec = all.iter().find(|c| c.id == id);
        assert!(spec.is_some(), "{id} should be listed");
        let desc = spec
            .and_then(|c| c.input_schema["properties"]["nets_override"]["description"].as_str())
            .unwrap_or("");
        assert!(
            desc == phrase,
            "{id} nets_override description should limit matching to the list: {desc}"
        );
    }
}
