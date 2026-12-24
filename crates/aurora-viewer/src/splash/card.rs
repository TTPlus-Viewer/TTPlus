//! What the startup splash draws, on the CPU (egui through the crash
//! window's software painter, `crash/software.rs`), whatever shows it: the
//! splash process's window (`window.rs`) or the Mac's (`mac.rs`).

use super::progress::{Bar, Step};
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{RichText, Vec2};
use std::time::Duration;

/// The card's size, in points.
pub const SIZE: Vec2 = Vec2::new(420.0, 236.0);
const LOGO: f32 = 62.0;
const BAR: f32 = 300.0;

pub struct Card {
    context: egui::Context,
    palette: Palette,
    painter: crate::crash::software::Painter,
    /// What lies under the content, painted once for a size.
    background: Option<([usize; 2], Vec<u32>)>,
    /// The last frame drawn, 0x00RRGGBB, and its size.
    pixels: Vec<u32>,
    pub(super) size: [usize; 2],
    logo: Option<egui::TextureHandle>,
    step: Step,
    forced: bool,
    /// Under the title: this executable's, or the one an update installs.
    version: String,
    bar: Bar,
}

impl Card {
    /// With its fonts, a few milliseconds.
    pub fn new() -> Card {
        let context = egui::Context::default();
        let theme = crate::theme::Theme::default();
        theme.apply(&context, 1.0);
        // the system's fonts for the scripts the embedded ones lack
        // (Japanese)
        crate::ui::fonts::fallback::wait();
        crate::ui::fonts::apply(&context, "");
        let forced = forced_step();
        Card {
            context,
            palette: theme.palette(),
            painter: Default::default(),
            background: None,
            pixels: Vec::new(),
            size: [0, 0],
            logo: None,
            step: forced.unwrap_or(Step::Starting),
            forced: forced.is_some(),
            version: aurora_version::version().to_owned(),
            bar: Bar::default(),
        }
    }

    pub fn context(&self) -> &egui::Context {
        &self.context
    }

    /// The start's step; whether the card is to be drawn again.
    pub fn set_step(&mut self, step: Step) -> bool {
        let changed = !self.forced && step != self.step;
        if changed {
            self.step = step;
        }
        changed
    }

    /// The version under the title; whether the card is to be drawn again.
    pub fn set_version(&mut self, version: String) -> bool {
        let changed = version != self.version;
        self.version = version;
        changed
    }

    /// Draws the card `size` pixels large, and says when it changes again
    /// by itself (the bar sliding).
    pub fn draw(&mut self, raw: egui::RawInput, size: [usize; 2]) -> Duration {
        let context = self.context.clone();
        let mut output = context.run_ui(raw, |ui| self.content(ui));
        let ppp = output.pixels_per_point;
        let primitives = context.tessellate(output.shapes, ppp);
        self.painter.update_textures(&output.textures_delta);
        if self.background.as_ref().is_none_or(|(d, _)| *d != size) {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32) / ppp);
            let clipped = context.tessellate(background(&self.palette, &context, rect), ppp);
            let mut pixels = startup_photo(&self.palette, size);
            self.painter.draw(&mut pixels, size, &clipped, ppp);
            self.background = Some((size, pixels));
        }
        if let Some((_, background)) = &self.background {
            self.pixels.clone_from(background);
        }
        self.size = size;
        self.painter.draw(&mut self.pixels, size, &primitives, ppp);
        self.painter.free_textures(&output.textures_delta);
        // the painter has applied them: egui asserts, in a build with debug
        // assertions, that none is dropped unhandled
        output.textures_delta.clear();
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::MAX, |o| o.repaint_delay)
    }

    /// The last frame drawn, 0x00RRGGBB from the top left.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// `AURORA_SPLASH_CAPTURE=<file.png>`: the last frame, as the splash
    /// closes.
    pub fn capture(&self) {
        let Some(path) = std::env::var_os("AURORA_SPLASH_CAPTURE") else {
            return;
        };
        if self.pixels.is_empty() {
            return;
        }
        let rgba: Vec<u8> = self
            .pixels
            .iter()
            .flat_map(|p| [(*p >> 16) as u8, (*p >> 8) as u8, *p as u8, 255])
            .collect();
        let [width, height] = self.size.map(|v| v as u32);
        if let Err(e) = image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8) {
            eprintln!("startup splash: capture not written: {e}");
        }
    }

    fn logo(&mut self) -> Option<egui::TextureHandle> {
        if self.logo.is_none() {
            let pixels = (LOGO * self.context.pixels_per_point() * 2.0).round() as u32;
            match image::load_from_memory(crate::app::logo_png()) {
                Ok(img) => {
                    let img = img.resize(pixels, pixels, image::imageops::FilterType::Triangle).to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    self.logo = Some(self.context.load_texture("splash-logo", ci, egui::TextureOptions::LINEAR));
                }
                Err(e) => eprintln!("startup splash: logo not decoded: {e}"),
            }
        }
        self.logo.clone()
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let fraction = self.bar.advance(self.step);
        let logo = self.logo();
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                if let Some(logo) = &logo {
                    ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(LOGO)));
                }
                ui.add_space(8.0);
                ui.label(RichText::new("TT+").size(19.0).strong().color(p.ink));
                ui.label(RichText::new(&self.version).size(10.0).color(p.muted_dim));
                ui.add_space(14.0);
                widgets::overlay_frame(ui.ctx(), &p)
                    .fill(p.panel.gamma_multiply(0.74))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(BAR);
                        let shown = ui.ctx().animate_value_with_time(ui.scope_id().with("startup_fraction"), fraction, 0.22);
                        ui.horizontal(|ui| {
                            let percent = aurora_i18n::number_text(&format!("{:.0} %", shown * 100.0));
                            ui.add(widgets::elided_label(ui, RichText::new(self.step.status()).size(12.0).color(p.ink), BAR - 56.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(percent).size(12.0).strong().color(p.teal));
                            });
                        });
                        ui.add_space(3.0);
                        widgets::progress_track(ui, &p, shown, BAR, None);
                    });

            });
        });
    }
}

/// `AURORA_DEMO_SPLASH=<step>`, in demo: that step shown whatever the start
/// does.
fn forced_step() -> Option<Step> {
    std::env::var_os("AURORA_DEMO")?;
    Step::parse(&std::env::var("AURORA_DEMO_SPLASH").ok()?)
}

/// `AURORA_DEMO_SPLASH_HOLD=<seconds>`, in demo: the splash stays open at
/// least that long.
pub fn hold() -> Option<Duration> {
    std::env::var_os("AURORA_DEMO")?;
    std::env::var("AURORA_DEMO_SPLASH_HOLD")
        .ok()?
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| Duration::from_secs_f32(s.min(600.0)))
}

/// Composite the Home photograph once per size, before Vulkan is available.
/// Keep the centre dark for the logo and dissolve into navy under the status.
fn startup_photo(p: &Palette, [w, h]: [usize; 2]) -> Vec<u32> {
    let rgb = |c: egui::Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
    let mut pixels = vec![rgb(p.navy); w * h];
    if w < 2 || h < 2 {
        return pixels;
    }
    let Ok(photo) = image::load_from_memory(include_bytes!("../ui/login/tt-home.webp")) else {
        return pixels;
    };
    // Cover the frame without stretching faces. Bias the crop towards the
    // centre of the photo so both faces remain clear of the logo.
    let scale = (w as f32 / photo.width() as f32).max(h as f32 / photo.height() as f32);
    let fitted = photo.resize_exact(
        ((photo.width() as f32 * scale).ceil() as u32).max(w as u32),
        ((photo.height() as f32 * scale).ceil() as u32).max(h as u32),
        image::imageops::FilterType::Triangle,
    );
    let left = (fitted.width() - w as u32) / 2;
    let photo = fitted.into_rgb8();
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for (x, y, pixel) in photo.enumerate_pixels() {
        if x < left || x >= left + w as u32 || y >= h as u32 { continue; }
        let x = x - left;
        let u = x as f32 / w as f32;
        let v = y as f32 / h as f32;
        let weight = (0.50 + 0.46 * smooth((u - 0.53) / 0.095)) * (1.0 - 0.50 * smooth((v - 0.50) / 0.30));
        let [r, g, b] = pixel.0;
        pixels[y as usize * w + x as usize] = rgb(p.navy.lerp_to_gamma(egui::Color32::from_rgb(r, g, b), weight));
    }
    pixels
}

/// Draw the shared accent and frame above the cached photograph.
fn background(p: &Palette, ctx: &egui::Context, rect: egui::Rect) -> Vec<egui::epaint::ClippedShape> {
    let mut shapes = Vec::new();
    let stroke = widgets::overlay_frame(ctx, p).stroke;
    let corners = ctx.global_style().visuals.window_corner_radius;
    shapes.push(egui::Shape::rect_stroke(rect, corners, stroke, egui::StrokeKind::Inside));
    shapes
        .into_iter()
        .map(|shape| egui::epaint::ClippedShape {
            clip_rect: rect,
            shape,
            transform_after_tessellation: egui::emath::TSTransform::IDENTITY,
        })
        .collect()
}
