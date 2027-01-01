//! In-app preview of a selected artifact: Gerber plots and board pictures on the
//! Layout canvas, text outputs in Manufacture, and plot geometry in the plot viewer.
//!
//! Context: issue #65. Read-only `artifact.generate` feeds `plot_read`, an SVG
//! texture, or a text pane.
//!
//! # Rules
//! - Preview never writes files; regeneration stays on the Outputs row buttons.
//! - Preview is skipped when generation fails or the kind has no supported preview.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs for `artifact.generate`
//! - crates/io/src/plot_read.rs for `parse_gerber_layer`
//! - crates/text/strings/en.json for artifact preview keys
//! - crates/ui-egui/src/plot_viewer.rs
//!
//! # Do not
//! - Parse plot files from disk here; generation is the single source.
use super::*;
use crate::selection::Selection;
use egui::{Color32, Context, Pos2, Rect, Stroke};
use pcbcraft_doc::Artifact;
use pcbcraft_io::{PlotLayer, PlotPackage, parse_gerber_layer};
use serde_json::{Value, json};

/// RGB for plot preview strokes on the Layout canvas (tests may count these marks).
pub(crate) const PLOT_PREVIEW_RGB: [u8; 3] = [230, 120, 40];

fn plot_kind(kind: &str) -> bool {
    matches!(
        kind,
        "copper_plot"
            | "mask_plot"
            | "silk_plot"
            | "paste_plot"
            | "profile_plot"
            | "conformal_coat_plot"
    )
}

fn text_kind(kind: &str) -> bool {
    matches!(
        kind,
        "bom" | "placement" | "placement_job" | "placement_yy1" | "drill_map"
    )
}

fn record<'a>(app: &'a App, rest: &str) -> Option<&'a Artifact> {
    crate::artifact_rows::record(&app.project, rest)
}

fn generated_text(app: &App, id: Id) -> Option<String> {
    let body = app.session.lock().ok().and_then(|s| {
        s.query("artifact.generate", json!({"id": id}), Some(app.revision))
            .ok()
    })?;
    let result = body.get("result")?;
    if let Some(files) = result.get("files").and_then(Value::as_array) {
        let first = files.first()?;
        let encoding = first.get("encoding")?.as_str()?;
        let payload = first.get("payload")?.as_str()?;
        return match encoding {
            "text" => Some(payload.to_owned()),
            "base64" => base64_decode(payload),
            _ => None,
        };
    }
    let encoding = result.get("encoding")?.as_str()?;
    let payload = result.get("payload")?.as_str()?;
    match encoding {
        "text" => Some(payload.to_owned()),
        "base64" => base64_decode(payload),
        _ => None,
    }
}

fn base64_decode(payload: &str) -> Option<String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .ok()?;
    String::from_utf8(bytes).ok()
}

fn parse_plot_layer(artifact: &Artifact, text: &str) -> Option<PlotLayer> {
    parse_gerber_layer(text, &artifact.path).ok()
}

fn svg_view_box(svg: &str) -> Option<(f64, f64, f64, f64)> {
    let marker = "viewBox=\"";
    let start = svg.find(marker)? + marker.len();
    let rest = &svg[start..];
    let end = rest.find('"')?;
    let nums: Vec<f64> = rest[..end]
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    match nums.as_slice() {
        [x, y, w, h] => Some((*x, *y, *w, *h)),
        _ => None,
    }
}

fn raster_texture(ctx: &Context, key: (u64, Id), svg: &str) -> Option<egui::load::SizedTexture> {
    let uri = format!("bytes://pcbcraft/artifact-raster/{}/{}.svg", key.0, key.1);
    let cache_id = egui::Id::new(("artifact-raster-uri", key.0, key.1));
    let cached_uri: Option<String> = ctx.data_mut(|d| d.get_temp(cache_id));
    if cached_uri.as_deref() != Some(uri.as_str()) {
        ctx.include_bytes(uri.clone(), svg.as_bytes().to_vec());
        ctx.data_mut(|d| d.insert_temp(cache_id, uri.clone()));
        crate::icons::install(ctx);
    }
    let size_hint = egui::load::SizeHint::Scale(2.0.into());
    match ctx.try_load_texture(&uri, egui::TextureOptions::LINEAR, size_hint) {
        Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture),
        Ok(egui::load::TexturePoll::Pending { .. }) => {
            ctx.request_repaint();
            None
        }
        Err(_) => None,
    }
}

impl App {
    /// Refreshes cached preview data when the selection or revision changes.
    pub(crate) fn refresh_artifact_preview(&mut self) {
        let Selection::Artifact(rest) = &self.subject else {
            self.artifact_preview_key = None;
            self.artifact_plot_viewer_key = None;
            self.artifact_preview_layer = None;
            self.artifact_preview_text = None;
            self.artifact_preview_raster_svg = None;
            return;
        };
        let Some(artifact) = record(self, rest).cloned() else {
            self.artifact_preview_key = None;
            self.artifact_plot_viewer_key = None;
            self.artifact_preview_layer = None;
            self.artifact_preview_text = None;
            self.artifact_preview_raster_svg = None;
            return;
        };
        let key = (self.revision, artifact.id);
        if self.artifact_preview_key == Some(key) {
            return;
        }
        self.artifact_preview_key = Some(key);
        self.artifact_plot_viewer_key = None;
        self.artifact_preview_layer = None;
        self.artifact_preview_text = None;
        self.artifact_preview_raster_svg = None;
        let Some(text) = generated_text(self, artifact.id) else {
            return;
        };
        if text_kind(&artifact.kind) {
            self.artifact_preview_text = Some(text);
            return;
        }
        if plot_kind(&artifact.kind) {
            self.artifact_preview_layer = parse_plot_layer(&artifact, &text);
            return;
        }
        if artifact.kind == "raster_image" {
            self.artifact_preview_raster_svg = Some(text);
        }
    }

    /// Fills the plot viewer from the selected plot artifact, when Manufacture is open.
    pub(crate) fn sync_artifact_plot_preview(&mut self) {
        self.refresh_artifact_preview();
        let key = match self.artifact_preview_key {
            Some(k) if self.artifact_preview_layer.is_some() => k,
            _ => return,
        };
        if self.artifact_plot_viewer_key == Some(key) {
            return;
        }
        self.artifact_plot_viewer_key = Some(key);
        let layer = match self.artifact_preview_layer.clone() {
            Some(layer) => layer,
            None => return,
        };
        self.plot_viewer.load_package(PlotPackage {
            layers: vec![layer],
            drill_tools: Vec::new(),
            drill_hits: Vec::new(),
            hints: Vec::new(),
        });
    }

    /// Scrollable text preview of the selected text artifact in Manufacture.
    pub(crate) fn artifact_text_preview_ui(&mut self, ui: &mut egui::Ui) {
        let Selection::Artifact(rest) = &self.subject else {
            return;
        };
        let Some(artifact) = record(self, rest).cloned() else {
            return;
        };
        if !text_kind(&artifact.kind) {
            return;
        }
        self.refresh_artifact_preview();
        let Some(text) = self.artifact_preview_text.as_ref() else {
            ui.label(t!("artifact.preview.failed"));
            return;
        };
        ui.label(egui::RichText::new(t!("artifact.preview.title")).strong());
        ui.label(
            egui::RichText::new(t!("artifact.preview.title.tip"))
                .font(crate::fonts::Role::Caption.font())
                .color(self.muted()),
        );
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                ui.add(egui::Label::new(crate::fonts::text(crate::fonts::Role::Mono, text)).wrap())
                    .named(&t!("artifact.preview.body"))
                    .on_hover_text(t!("artifact.preview.body.tip"));
            });
        ui.add_space(8.0);
    }

    /// Plot flashes and strokes for the selected plot artifact on the Layout canvas.
    pub(crate) fn paint_artifact_preview_overlay(
        &self,
        ctx: &Context,
        painter: &egui::Painter,
        rect: Rect,
        camera: super::Camera,
    ) {
        if self.tab != Tab::Pcb {
            return;
        }
        let Selection::Artifact(rest) = &self.subject else {
            return;
        };
        if record(self, rest).is_none() {
            return;
        }
        if let (Some(key), Some(svg)) = (
            self.artifact_preview_key,
            self.artifact_preview_raster_svg.as_ref(),
        ) && let Some(texture) = raster_texture(ctx, key, svg)
            && let Some((vb_x, vb_y, vb_w, vb_h)) = svg_view_box(svg)
        {
            let top_left = camera.screen(pcbcraft_geom::Point::new(vb_x, vb_y), rect);
            let bottom_right =
                camera.screen(pcbcraft_geom::Point::new(vb_x + vb_w, vb_y + vb_h), rect);
            let image_rect = Rect::from_two_pos(top_left, bottom_right);
            painter.image(
                texture.id,
                image_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::from_white_alpha(200),
            );
            return;
        }
        let Some(layer) = self.artifact_preview_layer.as_ref() else {
            return;
        };
        let color = Color32::from_rgb(
            PLOT_PREVIEW_RGB[0],
            PLOT_PREVIEW_RGB[1],
            PLOT_PREVIEW_RGB[2],
        );
        let stroke_w = (0.12 * camera.zoom).clamp(0.8, 4.0);
        for stroke in &layer.strokes {
            if stroke.points.len() < 2 {
                continue;
            }
            let pts: Vec<Pos2> = stroke
                .points
                .iter()
                .map(|(x, y)| camera.screen(pcbcraft_geom::Point::new(*x, *y), rect))
                .collect();
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(stroke_w, color));
            }
        }
        for region in &layer.regions {
            let pts: Vec<Pos2> = region
                .iter()
                .map(|(x, y)| camera.screen(pcbcraft_geom::Point::new(*x, *y), rect))
                .collect();
            painter.add(egui::Shape::closed_line(pts, Stroke::new(stroke_w, color)));
        }
        for flash in &layer.flashes {
            let center = camera.screen(pcbcraft_geom::Point::new(flash.x_mm, flash.y_mm), rect);
            let r = (0.18 * camera.zoom).clamp(2.0, 14.0);
            painter.circle_filled(center, r, color);
        }
    }
}
