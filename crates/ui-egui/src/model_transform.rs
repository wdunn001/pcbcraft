//! 3D model placement editor for project-library footprints.
use crate::App;
use crate::a11y::Named;
use crate::ui_kit::button::{Size, ghost_button};
use egui::{Color32, Pos2, Sense, Stroke, Vec2};
use pcbcraft_library::FootprintDefinition;
use pcbcraft_text::t;
use serde_json::json;
use std::path::Path;

pub(super) fn project_footprint_name(project: &pcbcraft_doc::Project, name: &str) -> bool {
    project
        .library
        .footprints
        .iter()
        .any(|f| f.name == name && f.model.is_some())
}

fn footprint_in_project_library(project: &pcbcraft_doc::Project, name: &str) -> bool {
    project.library.footprints.iter().any(|f| f.name == name)
}

fn optional_design_path(app: &App) -> Option<&str> {
    let trimmed = app.path.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn sync_model_from_project(app: &mut App, footprint_name: &str, draft: &mut FootprintDefinition) {
    if let Some(live) = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == footprint_name)
        .and_then(|f| f.model.clone())
    {
        draft.model = Some(live);
    }
}

fn triple_row(ui: &mut egui::Ui, label: &str, values: &mut [f64; 3], suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
            let r = ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut values[i])
                    .speed(0.05)
                    .suffix(suffix),
                3,
            ));
            if r.changed() {
                changed = true;
            }
            r.named(&format!("{label} {axis}"));
        }
    });
    changed
}

fn run_transform(app: &mut App, _name: &str, params: serde_json::Value) {
    app.run("library.footprint.set_model_transform", params);
}

fn companion_export_directory(app: &App, footprint_name: &str) -> Option<String> {
    if app.project_never_saved() || app.path.trim().is_empty() {
        return None;
    }
    let design = Path::new(&app.path);
    let parent = design.parent()?;
    let design_slug = design
        .file_stem()
        .and_then(|s| s.to_str())
        .map(companion_export_slug)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "design".into());
    let dir = parent
        .join("companion-cad")
        .join(design_slug)
        .join(companion_export_slug(footprint_name));
    if std::fs::create_dir_all(&dir).is_ok() {
        dir.to_str().map(str::to_owned)
    } else {
        None
    }
}

fn companion_export_failure_message(app: &App) -> String {
    if app.project_never_saved() || app.path.trim().is_empty() {
        t!("library.model_transform.save_design_for_companion")
    } else {
        t!("library.model_transform.companion_export_folder_failed")
    }
}

fn companion_base_name(footprint_name: &str) -> String {
    let trimmed: String = footprint_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = trimmed.trim_matches('_');
    if name.is_empty() {
        "part".into()
    } else {
        name.chars().take(119).collect()
    }
}

fn companion_export_slug(footprint_name: &str) -> String {
    let tag = &pcbcraft_io::content_sha256_hex(footprint_name.as_bytes())[..8];
    let max_base = 128usize.saturating_sub(1 + tag.len());
    let base = companion_base_name(footprint_name);
    let base: String = base.chars().take(max_base).collect();
    format!("{base}-{tag}")
}

/// Replace, open and reimport controls for a companion CAD project on this footprint.
pub(super) fn companion_cad_actions(
    ui: &mut egui::Ui,
    app: &mut App,
    footprint_name: &str,
    def: &mut FootprintDefinition,
    editable: bool,
) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let model_path = match def.model.as_ref() {
        None => {
            if ghost_button(
                ui,
                None,
                &t!("library.model_transform.replace_with_part"),
                &t!("library.model_transform.replace_with_part.tip"),
                Size::Small,
                editable && footprint_in_project_library(&app.project, footprint_name),
            )
            .named(&t!("library.model_transform.replace_with_part"))
            .clicked()
            {
                let Some(directory) = companion_export_directory(app, footprint_name) else {
                    app.message = companion_export_failure_message(app);
                    return;
                };
                let mut export = json!({
                    "name": footprint_name,
                    "directory": directory,
                    "base_name": companion_export_slug(footprint_name),
                });
                if let Some(design_path) = optional_design_path(app) {
                    export["design_path"] = json!(design_path);
                }
                app.run("library.footprint.export_companion_cad", export);
                sync_model_from_project(app, footprint_name, def);
                app.libws.model_rev += 1;
            }
            return;
        }
        Some(m) => m.path.clone(),
    };
    let companion = pcbcraft_io::is_companion_project_path(&model_path);
    if !companion
        && ghost_button(
            ui,
            None,
            &t!("library.model_transform.replace_with_part"),
            &t!("library.model_transform.replace_with_part.tip"),
            Size::Small,
            editable && footprint_in_project_library(&app.project, footprint_name),
        )
        .named(&t!("library.model_transform.replace_with_part"))
        .clicked()
    {
        let Some(directory) = companion_export_directory(app, footprint_name) else {
            app.message = companion_export_failure_message(app);
            return;
        };
        let mut export = json!({
            "name": footprint_name,
            "directory": directory,
            "base_name": companion_export_slug(footprint_name),
        });
        if let Some(design_path) = optional_design_path(app) {
            export["design_path"] = json!(design_path);
        }
        app.run("library.footprint.export_companion_cad", export);
        sync_model_from_project(app, footprint_name, def);
        app.libws.model_rev += 1;
    }
    if companion
        && ghost_button(
            ui,
            None,
            &t!("library.model_transform.open_in_cad_app"),
            &t!("library.model_transform.open_in_cad_app.tip"),
            Size::Small,
            editable,
        )
        .named(&t!("library.model_transform.open_in_cad_app"))
        .clicked()
    {
        let mut open = json!({"path": model_path});
        if let Some(design_path) = optional_design_path(app) {
            open["design_path"] = json!(design_path);
        }
        app.run("library.companion.open_project", open);
    }
    if companion
        && ghost_button(
            ui,
            None,
            &t!("library.model_transform.reimport"),
            &t!("library.model_transform.reimport.tip"),
            Size::Small,
            editable,
        )
        .named(&t!("library.model_transform.reimport"))
        .clicked()
    {
        let mut reimport = json!({"name": footprint_name});
        if let Some(design_path) = optional_design_path(app) {
            reimport["design_path"] = json!(design_path);
        }
        app.run("library.footprint.reimport_companion_cad", reimport);
        sync_model_from_project(app, footprint_name, def);
        app.libws.model_rev += 1;
    }
}

fn drag_plane(
    ui: &mut egui::Ui,
    title: &str,
    tip: &str,
    horizontal: f64,
    vertical: f64,
    on_drag: &mut dyn FnMut(f64, f64),
) {
    ui.label(title);
    let size = Vec2::new(ui.available_width().max(120.0), 96.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let response = response.on_hover_text(tip);
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(90)),
        egui::StrokeKind::Inside,
    );
    let mid = rect.center();
    let scale = (rect.width().min(rect.height()) * 0.35 / 5.0).max(4.0);
    let marker = Pos2::new(
        mid.x + (horizontal as f32) * scale,
        mid.y - (vertical as f32) * scale,
    );
    painter.circle_filled(marker, 5.0, Color32::from_rgb(120, 180, 255));
    painter.line_segment([mid, marker], Stroke::new(1.0, Color32::from_gray(140)));
    if response.dragged() {
        let delta = response.drag_delta();
        on_drag(
            horizontal + (delta.x as f64) / (scale as f64),
            vertical - (delta.y as f64) / (scale as f64),
        );
    }
}

pub(super) fn footprint_model_transform_panel(
    ui: &mut egui::Ui,
    app: &mut App,
    footprint_name: &str,
    def: &mut FootprintDefinition,
    companion_actions_editable: bool,
) {
    let Some(model) = def.model.as_mut() else {
        ui.label(t!("library.model_transform.no_model"));
        ui.horizontal(|ui| {
            companion_cad_actions(ui, app, footprint_name, def, companion_actions_editable);
        });
        return;
    };
    if !project_footprint_name(&app.project, footprint_name) {
        ui.label(t!("library.model_transform.save_first"));
        return;
    }

    ui.label(crate::fonts::title(t!("library.model_transform.heading")));
    ui.label(t!("library.model_transform.hint"));

    let mut offset = model.offset;
    let mut scale = model.scale;
    let mut rotate = model.rotate;

    let mm_suffix = format!(" {}", t!("unit.mm"));
    let degree_suffix = format!(" {}", t!("unit.degree"));
    let offset_changed = triple_row(
        ui,
        &t!("library.model_transform.offset"),
        &mut offset,
        &mm_suffix,
    );
    let scale_changed = triple_row(ui, &t!("library.model_transform.scale"), &mut scale, "");
    let rotate_changed = triple_row(
        ui,
        &t!("library.model_transform.rotate"),
        &mut rotate,
        &degree_suffix,
    );

    if offset_changed || scale_changed || rotate_changed {
        run_transform(
            app,
            footprint_name,
            json!({
                "name": footprint_name,
                "offset": offset,
                "scale": scale,
                "rotate": rotate,
            }),
        );
        sync_model_from_project(app, footprint_name, def);
        return;
    }

    ui.horizontal(|ui| {
        if ui
            .button(t!("library.model_transform.rotate_90"))
            .on_hover_text(t!("library.model_transform.rotate_90.tip"))
            .clicked()
        {
            run_transform(
                app,
                footprint_name,
                json!({"name": footprint_name, "preset": "rotate_90"}),
            );
        }
        if ui
            .button(t!("library.model_transform.mirror"))
            .on_hover_text(t!("library.model_transform.mirror.tip"))
            .clicked()
        {
            run_transform(
                app,
                footprint_name,
                json!({"name": footprint_name, "preset": "mirror"}),
            );
        }
        if ui
            .button(t!("library.model_transform.pin1_cycle"))
            .on_hover_text(t!("library.model_transform.pin1_cycle.tip"))
            .clicked()
        {
            run_transform(
                app,
                footprint_name,
                json!({"name": footprint_name, "preset": "pin1_cycle"}),
            );
        }
    });

    ui.separator();
    ui.label(t!("library.model_transform.drag_views"));
    let mut drag_commit = None;
    drag_plane(
        ui,
        &t!("library.model_transform.top_view"),
        &t!("library.model_transform.top_view.tip"),
        model.offset[0],
        model.offset[1],
        &mut |x, y| drag_commit = Some([x, y, model.offset[2]]),
    );
    if let Some(offset) = drag_commit {
        run_transform(
            app,
            footprint_name,
            json!({"name": footprint_name, "offset": offset}),
        );
        sync_model_from_project(app, footprint_name, def);
        return;
    }
    drag_plane(
        ui,
        &t!("library.model_transform.side_view"),
        &t!("library.model_transform.side_view.tip"),
        model.offset[1],
        model.offset[2],
        &mut |y, z| {
            drag_commit = Some([model.offset[0], y, z]);
        },
    );
    if let Some(offset) = drag_commit {
        run_transform(
            app,
            footprint_name,
            json!({"name": footprint_name, "offset": offset}),
        );
        sync_model_from_project(app, footprint_name, def);
    }

    ui.horizontal(|ui| {
        companion_cad_actions(ui, app, footprint_name, def, companion_actions_editable);
    });
    if let Some(path) = def.model.as_ref().map(|m| m.path.clone()) {
        ui.label(crate::fonts::caption(path).color(Color32::GRAY));
    }
}
