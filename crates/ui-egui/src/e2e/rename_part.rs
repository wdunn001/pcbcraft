//! Story: a part is renamed by typing a new reference in Properties.
use super::super::*;
use super::support::*;

fn reference_of(app: &App, id: Id) -> Option<String> {
    app.project.component(id).map(|c| c.reference.clone())
}

#[test]
fn a_newcomer_renames_a_part_in_properties_and_a_taken_name_is_refused() -> Result<(), String> {
    for tab in [Tab::Schematic, Tab::Pcb] {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.change_tab(tab);
        app.needs_fit = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let id = app
            .project
            .components
            .iter()
            .find(|c| c.reference == "R1")
            .map(|c| c.id)
            .ok_or("no R1")?;
        let selected = if tab == Tab::Pcb {
            app.project
                .board
                .footprints
                .iter()
                .find(|f| f.component == id)
                .map(|f| f.id)
                .ok_or("R1 is not on the board")?
        } else {
            id
        };
        app.select(Some(selected));
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

        type_into(&ctx, &mut app, "textinput:Reference", "J1")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(reference_of(&app, id).as_deref(), Some("R1"));
        assert!(app.message.contains("already named J1"), "{}", app.message);

        type_into(&ctx, &mut app, "textinput:Reference", "R9")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            reference_of(&app, id).as_deref(),
            Some("R9"),
            "{}",
            app.message
        );
        let table = pcbcraft_io::parts_table_csv(&app.project, &[], None, false)?;
        assert!(table.contains("R9"), "the parts list follows: {table}");

        app.tool_call("undo", json!({}));
        assert_eq!(reference_of(&app, id).as_deref(), Some("R1"), "one undo");
    }
    Ok(())
}
