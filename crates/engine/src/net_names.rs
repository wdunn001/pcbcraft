//! Named nets join across pages unless a net is private.
//!
//! A label placed with a typed name joins the public net of that name on any
//! page, or the private net on the same page only (see `label.place`). When a
//! design opens, `Project::merge_same_name_nets` folds repeated public names
//! into the first and leaves private nets apart, as one undo step after load.
//!
//! # Dependencies
//! - crates/doc/src/net_merge.rs (`Project::merge_same_name_nets`)
//!
//! # Do not
//! - Fold private nets into a public net of the same name on open.

use super::*;

impl Session {
    /// Replace the design with one just read from a file, folding nets that
    /// share a name.
    ///
    /// # Rules
    /// - The file's design is one undo step and the merge a second, so undo
    ///   after opening gives back the nets exactly as the file held them
    ///   (that state cannot be saved until the merge is redone).
    /// - The merged design must pass `Project::validate`; if it does not,
    ///   nothing is replaced.
    /// - Returns the revision and the merges, so the caller can tell the user.
    ///
    /// # Dependencies
    /// - crates/doc/src/net_merge.rs (`Project::merge_same_name_nets`)
    ///
    /// # Do not
    /// - Pass a design that was not read from a file: `Session::replace`
    ///   refuses a repeated name, this folds it.
    pub fn open_project(&mut self, project: Project) -> Result<Value, Error> {
        let mut merged_project = project.clone();
        let merged = merged_project.merge_same_name_nets();
        merged_project.validate()?;
        self.next_id = self
            .next_id
            .max(project.ids().max().unwrap_or(0).saturating_add(1));
        self.commit(project);
        if !merged.is_empty() {
            self.commit(merged_project);
        }
        let reroute = self.project.reroute_parts.clone();
        Ok(json!({"revision": self.revision, "merged": merged, "reroute": reroute}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare_wire(s: &mut Session, y: f64) -> Result<(), Error> {
        s.execute(
            "wire.draw",
            json!({"points":[{"x":0.0,"y":y},{"x":10.0,"y":y}]}),
            None,
        )?;
        Ok(())
    }

    fn net_named(s: &Session, name: &str) -> Vec<Id> {
        s.project
            .nets
            .iter()
            .filter(|n| n.name == name)
            .map(|n| n.id)
            .collect()
    }

    #[test]
    fn label_place_creates_the_net_when_a_typed_name_is_missing() -> Result<(), Error> {
        let mut s = Session::default();
        assert!(net_named(&s, "SIG").is_empty());
        let out = s.execute(
            "label.place",
            json!({"kind":"label","name":"SIG","position":{"x":5.0,"y":5.0}}),
            None,
        )?;
        assert_eq!(out["result"]["created"], json!(true));
        assert_eq!(net_named(&s, "SIG").len(), 1);
        assert_eq!(s.project.labels.len(), 1);
        assert_eq!(
            Some(s.project.labels[0].net),
            net_named(&s, "SIG").first().copied()
        );
        s.undo()?;
        assert!(net_named(&s, "SIG").is_empty(), "undo removes the made net");
        assert!(s.project.labels.is_empty());
        Ok(())
    }

    #[test]
    fn label_place_needs_a_net_or_a_name_and_trims_the_name() -> Result<(), Error> {
        let mut s = Session::default();
        assert!(
            s.execute(
                "label.place",
                json!({"kind":"label","position":{"x":1.0,"y":1.0}}),
                None
            )
            .is_err()
        );
        assert!(
            s.execute(
                "label.place",
                json!({"kind":"label","name":"   ","position":{"x":1.0,"y":1.0}}),
                None
            )
            .is_err()
        );
        s.execute(
            "label.place",
            json!({"kind":"label","name":"  CLK ","position":{"x":1.0,"y":1.0}}),
            None,
        )?;
        assert_eq!(net_named(&s, "CLK").len(), 1, "the stored name is trimmed");
        assert!(s.project.validate().is_ok());
        Ok(())
    }

    #[test]
    fn labels_of_one_name_put_two_wires_on_one_net() -> Result<(), Error> {
        let mut s = Session::default();
        bare_wire(&mut s, 0.0)?;
        bare_wire(&mut s, 20.0)?;
        for y in [0.0, 20.0] {
            s.execute(
                "label.place",
                json!({"kind":"label","name":"SIG","position":{"x":5.0,"y":y}}),
                None,
            )?;
        }
        let sig = net_named(&s, "SIG");
        assert_eq!(sig.len(), 1, "one net carries the name");
        assert!(
            s.project
                .drawn_wires
                .iter()
                .all(|w| w.net == sig.first().copied()),
            "both wires sit on that net"
        );
        assert!(
            s.project
                .labels
                .iter()
                .all(|l| Some(l.net) == sig.first().copied())
        );
        Ok(())
    }

    #[test]
    fn a_label_name_on_a_wired_net_renames_it_or_merges_into_the_named_net() -> Result<(), Error> {
        let mut s = Session::default();
        let a = s.execute("net.create", json!({"name":"A"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let b = s.execute("net.create", json!({"name":"B"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "wire.draw",
            json!({"points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0}],"net":a}),
            None,
        )?;
        s.execute(
            "wire.draw",
            json!({"points":[{"x":0.0,"y":9.0},{"x":10.0,"y":9.0}],"net":b}),
            None,
        )?;
        let out = s.execute(
            "label.place",
            json!({"kind":"label","net":a,"name":"SIG","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        assert_eq!(out["result"]["merged"], json!(null));
        assert_eq!(s.project.net_name(a), "SIG", "a free name renames the net");
        let out = s.execute(
            "label.place",
            json!({"kind":"label","net":b,"name":"SIG","position":{"x":5.0,"y":9.0}}),
            None,
        )?;
        assert_eq!(out["result"]["merged"], json!(b));
        assert_eq!(
            net_named(&s, "SIG"),
            vec![a],
            "the older net keeps the name"
        );
        assert!(s.project.nets.iter().all(|n| n.id != b));
        assert!(s.project.drawn_wires.iter().all(|w| w.net == Some(a)));
        assert!(s.project.validate().is_ok());
        Ok(())
    }

    #[test]
    fn power_label_style_round_trips_and_only_power_takes_one() -> Result<(), Error> {
        let mut s = Session::default();
        for style in Label::POWER_STYLES {
            s.execute(
                "label.place",
                json!({"kind":"power","name":"3V3","style":style,"position":{"x":1.0,"y":1.0}}),
                None,
            )?;
        }
        assert_eq!(net_named(&s, "3V3").len(), 1, "four symbols, one rail");
        let styles: Vec<&str> = s.project.labels.iter().map(|l| l.style.as_str()).collect();
        assert_eq!(styles, ["ground", "bar", "arrow", "negative"]);
        let text = serde_json::to_string(&s.project).map_err(|e| Error::Invalid(e.to_string()))?;
        let back: Project =
            serde_json::from_str(&text).map_err(|e| Error::Invalid(e.to_string()))?;
        assert_eq!(
            back.labels, s.project.labels,
            "the style survives save and load"
        );
        for bad in [
            json!({"kind":"power","name":"5V","style":"pennant","position":{"x":1.0,"y":1.0}}),
            json!({"kind":"label","name":"5V","style":"bar","position":{"x":1.0,"y":1.0}}),
        ] {
            assert!(s.execute("label.place", bad, None).is_err());
        }
        let first = s.project.labels[0].id;
        s.execute("label.set", json!({"id":first,"style":"arrow"}), None)?;
        assert_eq!(s.project.labels[0].style, "arrow");
        assert!(
            s.execute("label.set", json!({"id":first,"style":"arrow"}), None)
                .is_err(),
            "setting the style it already has is refused"
        );
        Ok(())
    }

    fn two_nets_named_x() -> Result<Session, Error> {
        let mut s = Session::default();
        for (i, id) in [101, 102].into_iter().enumerate() {
            s.project.nets.push(Net {
                id,
                name: "X".into(),
                ..Default::default()
            });
            let y = 10.0 * i as f64;
            s.project.drawn_wires.push(DrawnWire {
                id: id + 100,
                net: Some(id),
                points: vec![Point::new(0.0, y), Point::new(10.0, y)],
            });
        }
        Ok(s)
    }

    #[test]
    fn opening_a_design_merges_nets_that_share_a_name_in_one_undo_step() -> Result<(), Error> {
        let source = two_nets_named_x()?;
        let mut s = Session::default();
        let out = s.open_project(source.project)?;
        let merged = out["merged"].as_array().ok_or_else(missing)?;
        assert_eq!(merged.len(), 1, "one name was repeated");
        assert_eq!(merged[0]["name"], json!("X"));
        assert_eq!(merged[0]["merged"].as_array().map(Vec::len), Some(1));
        assert_eq!(merged[0]["pins"], json!(0));
        assert!(s.project.validate().is_ok(), "the opened design is valid");
        assert_eq!(net_named(&s, "X").len(), 1);
        assert!(
            s.project
                .drawn_wires
                .iter()
                .all(|w| w.net == net_named(&s, "X").first().copied()),
            "both wires now sit on the kept net"
        );
        s.undo()?;
        assert_eq!(net_named(&s, "X").len(), 2, "one undo restores both nets");
        s.undo()?;
        assert!(
            s.project.nets.is_empty(),
            "the next undo is the load itself"
        );
        Ok(())
    }

    #[test]
    fn opening_a_design_without_repeated_names_records_no_extra_step() -> Result<(), Error> {
        let mut source = Session::default();
        source.execute("net.create", json!({"name":"A"}), None)?;
        source.execute("net.create", json!({"name":"B"}), None)?;
        let mut s = Session::default();
        let out = s.open_project(source.project.clone())?;
        assert_eq!(out["merged"], json!([]));
        s.undo()?;
        assert!(!s.can_undo(), "only the load itself was recorded");
        Ok(())
    }

    #[test]
    fn a_file_with_repeated_net_names_loads_for_open_but_not_as_valid() -> Result<(), Error> {
        let source = two_nets_named_x()?;
        let text =
            serde_json::to_string(&source.project).map_err(|e| Error::Invalid(e.to_string()))?;
        let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
        let path = dir.path().join("twins.pcbcraft");
        std::fs::write(&path, text).map_err(|e| Error::Invalid(e.to_string()))?;
        assert!(
            pcbcraft_io::load(&path).is_err(),
            "the strict reader still refuses a repeated name"
        );
        let mut s = Session::default();
        let out = s.open_project(pcbcraft_io::load_for_open(&path).map_err(Error::Invalid)?)?;
        assert_eq!(out["merged"].as_array().map(Vec::len), Some(1));
        assert_eq!(net_named(&s, "X").len(), 1);
        Ok(())
    }

    #[test]
    fn setting_a_multi_page_net_private_splits_other_pages_and_undoes_in_one_step()
    -> Result<(), Error> {
        let mut s = Session::default();
        let sheet1 =
            s.execute("schematic.new_sheet", json!({"name": "Page 1"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        let r1 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":10.0},"sheet":0}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let r2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":10.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": r2, "sheet": sheet1}),
            None,
        )?;
        let net = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.connect",
            json!({"net":net,"pins":[{"component":r1,"pin":"1"},{"component":r2,"pin":"1"}]}),
            None,
        )?;
        assert!(
            s.execute("net.set_private", json!({"id":net,"private":true}), None)
                .is_err(),
            "multi-page net requires keep_page"
        );
        let out = s.execute(
            "net.set_private",
            json!({"id":net,"private":true,"keep_page":0}),
            None,
        )?;
        assert_eq!(out["result"]["private"], json!(true));
        let split = out["result"]["split"].as_array().ok_or_else(missing)?;
        assert_eq!(split.len(), 1);
        assert_eq!(
            net_named(&s, "SIG").len(),
            2,
            "each page now has its own private SIG"
        );
        assert!(s.project.nets.iter().all(|n| n.private));

        // Placing a label named SIG on a third page must not join either private net.
        let sheet2 =
            s.execute("schematic.new_sheet", json!({"name": "Page 2"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        let r3 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R3","value":"1k","position":{"x":30.0,"y":30.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": r3, "sheet": sheet2}),
            None,
        )?;
        let r3_pos = s
            .project
            .components
            .iter()
            .find(|c| c.id == r3)
            .and_then(|c| c.pin_position("1"))
            .ok_or_else(missing)?;
        s.execute(
            "label.place",
            json!({"kind":"label","name":"SIG","position":{"x":r3_pos.x,"y":r3_pos.y}}),
            None,
        )?;
        assert_eq!(
            net_named(&s, "SIG").len(),
            3,
            "new public SIG stays separate"
        );

        // Setting the original private net public again joins it to the public SIG in one undo step.
        let pub_out = s.execute("net.set_private", json!({"id":net,"private":false}), None)?;
        assert!(pub_out["result"]["merged_into"].is_u64());
        assert_eq!(net_named(&s, "SIG").len(), 2, "merged back into public SIG");

        s.undo()?;
        assert_eq!(
            net_named(&s, "SIG").len(),
            3,
            "one undo restores the private net"
        );
        Ok(())
    }

    #[test]
    fn power_global_and_port_nets_cannot_be_set_private() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute(
            "label.place",
            json!({"kind":"power","name":"VCC","style":"bar","position":{"x":5.0,"y":5.0}}),
            None,
        )?;
        let vcc = net_named(&s, "VCC")[0];
        assert!(
            s.execute("net.set_private", json!({"id":vcc,"private":true}), None)
                .is_err()
        );
        let sig = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "label.place",
            json!({"kind":"global","net":sig,"position":{"x":5.0,"y":10.0}}),
            None,
        )?;
        assert!(
            s.execute("net.set_private", json!({"id":sig,"private":true}), None)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn private_net_works_with_disconnect_zone_netclass_and_preserves_settings_and_copper_on_split()
    -> Result<(), Error> {
        let mut s = Session::default();
        let sheet1 =
            s.execute("schematic.new_sheet", json!({"name": "Page 1"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        let r1 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let r2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":30.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let r3 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R3","value":"1k","position":{"x":50.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": r2, "sheet": sheet1}),
            None,
        )?;
        s.execute(
            "schematic.move_component",
            json!({"id": r3, "sheet": sheet1}),
            None,
        )?;
        let net = s.execute("net.create", json!({"name":"CLK"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.set_properties",
            json!({"id": net, "impedance_target": 50.0, "current": 1.5}),
            None,
        )?;
        s.execute(
            "net.connect",
            json!({"net":net,"pins":[
                {"component":r1,"pin":"1"},
                {"component":r2,"pin":"1"},
                {"component":r3,"pin":"1"}
            ]}),
            None,
        )?;
        s.execute("board.sync", json!({}), None)?;
        let fp2 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == r2)
            .ok_or_else(missing)?;
        let fp3 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == r3)
            .ok_or_else(missing)?;
        let p2 = fp2.pad_position("1").ok_or_else(missing)?;
        let p3 = fp3.pad_position("1").ok_or_else(missing)?;
        s.execute(
            "track.add",
            json!({"net":net,"layer":"F.Cu","width":0.25,"start":{"x":p2.x,"y":p2.y},"end":{"x":p3.x,"y":p3.y}}),
            None,
        )?;

        let out = s.execute(
            "net.set_private",
            json!({"id":net,"private":true,"keep_page":0}),
            None,
        )?;
        let split_id = out["result"]["split"][0].as_u64().ok_or_else(missing)?;
        let split_net = s
            .project
            .nets
            .iter()
            .find(|n| n.id == split_id)
            .ok_or_else(missing)?;
        assert_eq!(split_net.impedance_target, Some(50.0));
        assert_eq!(split_net.current, Some(1.5));
        assert!(
            s.project.board.tracks.iter().all(|t| t.net == split_id),
            "routed track between moved pads follows them to the new private net"
        );
        s.project.validate().map_err(Error::Invalid)?;

        // Private net works with netclass.assign, zone.place, and net.disconnect.
        let cls = s.execute(
            "netclass.add",
            json!({"name":"HS","clearance":0.2,"width":0.2}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute("netclass.assign", json!({"net":net,"class":cls}), None)?;
        s.execute(
            "zone.place",
            json!({"net":net,"layer":"F.Cu","outline":[{"x":0.0,"y":0.0},{"x":20.0,"y":0.0},{"x":20.0,"y":20.0},{"x":0.0,"y":20.0},{"x":0.0,"y":0.0}]}),
            None,
        )?;
        s.execute(
            "net.disconnect",
            json!({"net":net,"pins":[{"component":r1,"pin":"1"}]}),
            None,
        )?;
        Ok(())
    }

    #[test]
    fn label_place_does_not_merge_private_net_and_joins_private_net_on_own_page()
    -> Result<(), Error> {
        let mut s = Session::default();
        let sheet1 =
            s.execute("schematic.new_sheet", json!({"name": "Page 1"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        let r1 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let r2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":10.0,"y":10.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": r2, "sheet": sheet1}),
            None,
        )?;

        let pub_sig = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.connect",
            json!({"net":pub_sig,"pins":[{"component":r2,"pin":"1"}]}),
            None,
        )?;

        let priv_net = s.execute("net.create", json!({"name":"LOCAL"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.connect",
            json!({"net":priv_net,"pins":[{"component":r1,"pin":"1"}]}),
            None,
        )?;
        s.execute(
            "net.set_private",
            json!({"id":priv_net,"private":true}),
            None,
        )?;

        // Placing a label with net=priv_net and name="SIG" renames priv_net without merging into pub_sig.
        let r1_pos = s.project.components[0]
            .pin_position("1")
            .ok_or_else(missing)?;
        let out = s.execute(
            "label.place",
            json!({"kind":"label","net":priv_net,"name":"SIG","position":{"x":r1_pos.x,"y":r1_pos.y}}),
            None,
        )?;
        assert_eq!(out["result"]["merged"], json!(null));
        assert_eq!(net_named(&s, "SIG").len(), 2);

        // Placing a label by name="SIG" on Main (r1's pin) joins priv_net, not pub_sig.
        let r1_pin2 = s.project.components[0]
            .pin_position("2")
            .ok_or_else(missing)?;
        let out2 = s.execute(
            "label.place",
            json!({"kind":"label","name":"SIG","position":{"x":r1_pin2.x,"y":r1_pin2.y}}),
            None,
        )?;
        assert_eq!(out2["result"]["net"], json!(priv_net));
        assert_eq!(net_named(&s, "SIG").len(), 2);
        Ok(())
    }

    #[test]
    fn split_keeps_kept_page_route_removes_only_bridge_and_label_sheet_separates_same_coords()
    -> Result<(), Error> {
        let mut s = Session::default();
        let sheet1 =
            s.execute("schematic.new_sheet", json!({"name": "Page 1"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        // R1 and R2 sit at the exact same schematic coordinates on different pages.
        let r1 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":20.0,"y":20.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let r2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":20.0,"y":20.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": r2, "sheet": sheet1}),
            None,
        )?;
        let r1_pos = s.project.components[0]
            .pin_position("1")
            .ok_or_else(missing)?;
        let priv_id = s.execute(
            "label.place",
            json!({"kind":"label","name":"SIG","position":{"x":r1_pos.x,"y":r1_pos.y},"sheet":0}),
            None,
        )?["result"]["net"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.set_private",
            json!({"id": priv_id, "private": true}),
            None,
        )?;
        let pub_id = s.execute(
            "label.place",
            json!({"kind":"label","name":"SIG","position":{"x":r1_pos.x,"y":r1_pos.y},"sheet":sheet1}),
            None,
        )?["result"]["net"]
            .as_u64()
            .ok_or_else(missing)?;
        assert_ne!(priv_id, pub_id, "explicit sheet separates same-coord parts");

        // Now test bridge-only copper removal with a T-junction.
        let k1 = r1;
        let k2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"K2","value":"1k","position":{"x":40.0,"y":20.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let m1 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"M1","value":"1k","position":{"x":60.0,"y":20.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": m1, "sheet": sheet1}),
            None,
        )?;
        let m2 = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"M2","value":"1k","position":{"x":80.0,"y":20.0}}),
            None,
        )?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "schematic.move_component",
            json!({"id": m2, "sheet": sheet1}),
            None,
        )?;
        let bus = s.execute("net.create", json!({"name":"BUS"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        s.execute(
            "net.connect",
            json!({"net":bus,"pins":[
                {"component":k1,"pin":"2"},
                {"component":k2,"pin":"2"},
                {"component":m1,"pin":"2"},
                {"component":m2,"pin":"2"}
            ]}),
            None,
        )?;
        s.execute("board.sync", json!({}), None)?;
        let fp_pos = |s: &Session, cid: Id| -> Result<Point, Error> {
            s.project
                .board
                .footprints
                .iter()
                .find(|f| f.component == cid)
                .and_then(|f| f.pad_position("2"))
                .ok_or_else(missing)
        };
        let pk1 = fp_pos(&s, k1)?;
        let pk2 = fp_pos(&s, k2)?;
        let pm1 = fp_pos(&s, m1)?;
        let pm2 = fp_pos(&s, m2)?;
        let mid_k = Point::new((pk1.x + pk2.x) / 2.0, (pk1.y + pk2.y) / 2.0);
        // Kept-page route: pk1 -> pk2
        s.execute(
            "track.add",
            json!({"net":bus,"layer":"F.Cu","width":0.25,"start":pk1,"end":pk2}),
            None,
        )?;
        // T-junction bridge from midpoint of kept route to pm1
        s.execute(
            "track.add",
            json!({"net":bus,"layer":"F.Cu","width":0.25,"start":mid_k,"end":pm1}),
            None,
        )?;
        // Moved-page route: pm1 -> pm2
        s.execute(
            "track.add",
            json!({"net":bus,"layer":"F.Cu","width":0.25,"start":pm1,"end":pm2}),
            None,
        )?;
        let out = s.execute(
            "net.set_private",
            json!({"id":bus,"private":true,"keep_page":0}),
            None,
        )?;
        let split_id = out["result"]["split"][0].as_u64().ok_or_else(missing)?;
        assert_eq!(
            out["result"]["removed_tracks"],
            json!(1),
            "only the bridge is removed"
        );
        assert_eq!(
            s.project
                .board
                .tracks
                .iter()
                .filter(|t| t.net == bus)
                .count(),
            1,
            "kept-page track survives"
        );
        assert_eq!(
            s.project
                .board
                .tracks
                .iter()
                .filter(|t| t.net == split_id)
                .count(),
            1,
            "moved-page track moves to the new private net"
        );
        Ok(())
    }

    #[test]
    fn split_over_three_pages_cuts_copper_between_the_two_moved_pages() -> Result<(), Error> {
        let mut s = Session::default();
        let mut parts = Vec::new();
        for (reference, x) in [("R1", 10.0), ("R2", 30.0), ("R3", 50.0)] {
            let id = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":reference,"value":"1k","position":{"x":x,"y":10.0}}),
                None,
            )?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
            parts.push(id);
        }
        for (part, name) in [(parts[1], "Page 1"), (parts[2], "Page 2")] {
            let sheet =
                s.execute("schematic.new_sheet", json!({"name": name}), None)?["result"]["id"]
                    .as_u64()
                    .ok_or_else(missing)?;
            s.execute(
                "schematic.move_component",
                json!({"id": part, "sheet": sheet}),
                None,
            )?;
        }
        let net = s.execute("net.create", json!({"name":"CLK"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        let pins: Vec<Value> = parts
            .iter()
            .map(|id| json!({"component":id,"pin":"1"}))
            .collect();
        s.execute("net.connect", json!({"net":net,"pins":pins}), None)?;
        s.execute("board.sync", json!({}), None)?;
        let pad = |s: &Session, component: Id| -> Result<Point, Error> {
            s.project
                .board
                .footprints
                .iter()
                .find(|f| f.component == component)
                .and_then(|f| f.pad_position("1"))
                .ok_or_else(missing)
        };
        let p2 = pad(&s, parts[1])?;
        let p3 = pad(&s, parts[2])?;
        let corner = Point::new((p2.x + p3.x) / 2.0, p2.y + 20.0);
        // Two front segments join the second and third pages, away from the first.
        for (start, end) in [(p2, corner), (corner, p3)] {
            s.execute(
                "track.add",
                json!({"net":net,"layer":"F.Cu","width":0.25,"start":start,"end":end}),
                None,
            )?;
        }
        // A bottom track passes under both front pads without touching them.
        s.execute(
            "track.add",
            json!({"net":net,"layer":"B.Cu","width":0.25,"start":p2,"end":p3}),
            None,
        )?;

        let out = s.execute(
            "net.set_private",
            json!({"id":net,"private":true,"keep_page":0}),
            None,
        )?;
        assert_eq!(out["result"]["removed_tracks"], json!(1), "one cut");
        let (bottom, front): (Vec<_>, Vec<_>) = s
            .project
            .board
            .tracks
            .iter()
            .partition(|t| t.layer == pcbcraft_doc::Layer::Back);
        assert!(
            bottom.len() == 1 && bottom[0].net == net,
            "copper under a front pad is left alone"
        );
        assert_eq!(front.len(), 1);
        let part = if front[0].start.distance(p2) < 1e-6 {
            parts[1]
        } else {
            parts[2]
        };
        let pin_net = s
            .project
            .components
            .iter()
            .find(|c| c.id == part)
            .and_then(|c| c.pins.iter().find(|p| p.number == "1"))
            .and_then(|p| p.net);
        assert_eq!(Some(front[0].net), pin_net, "the stub follows its pad");
        assert_ne!(front[0].net, net);
        s.project.validate().map_err(Error::Invalid)?;
        Ok(())
    }

    #[test]
    fn split_retargets_pin_wires_and_removes_one_that_crosses_pages() -> Result<(), Error> {
        let mut s = Session::default();
        let sheet =
            s.execute("schematic.new_sheet", json!({"name": "Page 1"}), None)?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
        let mut parts = Vec::new();
        for (reference, x) in [("R1", 10.0), ("R2", 30.0), ("R3", 50.0)] {
            let id = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":reference,"value":"1k","position":{"x":x,"y":10.0}}),
                None,
            )?["result"]["id"]
                .as_u64()
                .ok_or_else(missing)?;
            parts.push(id);
        }
        for part in [parts[1], parts[2]] {
            s.execute(
                "schematic.move_component",
                json!({"id": part, "sheet": sheet}),
                None,
            )?;
        }
        let net = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
            .as_u64()
            .ok_or_else(missing)?;
        for (from, to) in [(parts[0], parts[1]), (parts[1], parts[2])] {
            s.execute(
                "wire.connect",
                json!({"from":{"component":from,"pin":"1"},"to":{"component":to,"pin":"1"},"net":net}),
                None,
            )?;
        }

        let out = s.execute(
            "net.set_private",
            json!({"id":net,"private":true,"keep_page":0}),
            None,
        )?;
        assert_eq!(out["result"]["removed_wires"], json!(1));
        let split = out["result"]["split"][0].as_u64().ok_or_else(missing)?;
        assert_eq!(s.project.wires.len(), 1);
        assert_eq!(s.project.wires[0].net, split);
        assert_eq!(s.project.wires[0].from.component, parts[1]);
        s.project.validate().map_err(Error::Invalid)?;
        Ok(())
    }
}
