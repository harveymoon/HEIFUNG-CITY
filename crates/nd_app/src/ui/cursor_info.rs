//! [r24-cursor] One box beside the pointer.
//!
//! Harvey 2026-11-30: "overlapping hover overlays?! how many hover-overlay
//! systems do we have in parallel?" Placing an airport showed the tool's
//! red refusal under a second card that said "click to build". Now every
//! system that has something to say at the pointer *submits* a
//! [`CursorInfo`] for this pass ([`submit`]), and [`draw`] paints the one
//! that matters most, after all of them: one box, one place (the pointer
//! +18, +18, flipped near the screen's edges), one layer (Tooltip), one
//! style (the dark popup with a red, amber or green stripe), hidden over
//! the UI and while City Data covers the map.
//!
//! Who wins ([`Priority`], first is strongest):
//! 1. a refusal from the tool in use (build, zone, clean-up, interchange);
//! 2. that tool's warning (dirty industry next door);
//! 3. that tool's offer: what a click would build, with its costs;
//! 4. editor tips: the Intersection editor's lane, the line editor's "+";
//! 5. map-icon tips: a power outage;
//! 6. the Inspect cards: lot, street, underground.
//!
//! 3D highlights (the plot wall, ghosts) and labels pinned to places on
//! the map are not cursor boxes and stay as they are.
//!
//! The remote API's pin (`tool {hover | cursor}`) stands in for the
//! pointer: the box is drawn at the pin ([`pointer`]), so a screenshot
//! shows what a player would see there.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme;

/// Which box wins when several have something to say: the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// The tool in use refuses: why.
    Refusal,
    /// The tool would go ahead, with a warning.
    Warning,
    /// The tool would go ahead: what, and what it costs.
    Offer,
    /// An editor's tip (lane arrows, a line's stops).
    Editor,
    /// A tip for an icon on the map (power outage).
    MapIcon,
    /// The general Inspect read-outs.
    Inspect,
}

impl Priority {
    pub fn key(self) -> &'static str {
        match self {
            Priority::Refusal => "refusal",
            Priority::Warning => "warning",
            Priority::Offer => "offer",
            Priority::Editor => "editor",
            Priority::MapIcon => "map_icon",
            Priority::Inspect => "inspect",
        }
    }
}

/// How a line reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// Secondary detail.
    Weak,
    /// Good news: "click to build", joins a park.
    Good,
    /// Why not.
    Bad,
    /// A caution.
    Warn,
    /// A colour of the line's own (the Inspect card's history, shore, ...).
    Rgb(u8, u8, u8),
}

/// One line of a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
}

impl Line {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Line { text: text.into(), tone }
    }
    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Plain)
    }
    pub fn weak(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Weak)
    }
    pub fn good(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Good)
    }
    pub fn bad(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Bad)
    }
    pub fn warn(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Warn)
    }
}

/// What one system wants to say beside the pointer this pass.
#[derive(Clone, Debug, PartialEq)]
pub struct CursorInfo {
    /// Who said it (for the remote API and tests): "build", "zone", ...
    pub source: &'static str,
    pub priority: Priority,
    pub title: String,
    pub lines: Vec<Line>,
}

impl CursorInfo {
    pub fn new(source: &'static str, priority: Priority, title: impl Into<String>, lines: Vec<Line>) -> Self {
        CursorInfo { source, priority, title: title.into(), lines }
    }

    /// The stripe down the box's left side.
    pub fn stripe(&self) -> Option<egui::Color32> {
        match self.priority {
            Priority::Refusal => Some(RED),
            Priority::Warning | Priority::MapIcon => Some(AMBER),
            Priority::Offer => Some(theme::GOOD_BRIGHT),
            Priority::Editor => Some(CYAN),
            Priority::Inspect => None,
        }
    }

    /// All its text, for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn text(&self) -> String {
        std::iter::once(self.title.as_str()).chain(self.lines.iter().map(|l| l.text.as_str())).collect::<Vec<_>>().join("\n")
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "source": self.source, "priority": self.priority.key(), "title": self.title, "lines": self.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>() })
    }
}

const RED: egui::Color32 = egui::Color32::from_rgb(235, 70, 80);
const BAD_TEXT: egui::Color32 = egui::Color32::from_rgb(255, 130, 120);
const AMBER: egui::Color32 = theme::AMBER;
const CYAN: egui::Color32 = egui::Color32::from_rgb(90, 220, 255);

/// The pass's submissions.
#[derive(Clone, Default)]
struct Board {
    pass: u64,
    items: Vec<CursorInfo>,
}

fn board_id() -> egui::Id {
    egui::Id::new("r24_cursor_info_board")
}

fn pin_id() -> egui::Id {
    egui::Id::new("r24_cursor_info_pin")
}

/// Say something beside the pointer this pass (it shows if nothing
/// stronger is said).
pub fn submit(ctx: &egui::Context, info: CursorInfo) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let b = d.get_temp_mut_or_default::<Board>(board_id());
        if b.pass != pass {
            b.items.clear();
            b.pass = pass;
        }
        b.items.push(info);
    });
}

/// This pass's submissions, taken off the board.
fn take(ctx: &egui::Context) -> Vec<CursorInfo> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let b = d.get_temp_mut_or_default::<Board>(board_id());
        let items = if b.pass == pass { std::mem::take(&mut b.items) } else { Vec::new() };
        b.items.clear();
        items
    })
}

/// The box that is shown: the strongest, the first submitted on a tie.
pub fn pick(items: &[CursorInfo]) -> Option<&CursorInfo> {
    items.iter().enumerate().min_by_key(|(k, i)| (i.priority, *k)).map(|(_, i)| i)
}

/// Where the remote API's pin is on screen this pass, if one is set.
pub fn pin(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.data(|d| d.get_temp::<Option<egui::Pos2>>(pin_id())).flatten()
}

/// The point the box belongs to: the remote pin on screen, else the pointer.
pub fn pointer(ctx: &egui::Context) -> Option<egui::Pos2> {
    pin(ctx).or_else(|| ctx.pointer_latest_pos())
}

/// [r24-cursor] Before the pass's UI: the remote pin's place on screen.
pub fn place_pin(mut contexts: EguiContexts, tools: Res<crate::tools::ToolState>, sim: Res<crate::sim::Sim>, cams: Query<(&Camera, &GlobalTransform), With<crate::camera::OrbitCamera>>) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let at = tools.cursor_pin.and_then(|p| {
        let (camera, gt) = cams.iter().next()?;
        let v = camera.world_to_viewport(gt, Vec3::new(p.x, nd_procgen::drawn_ground::surface(&sim.world, p), p.y)).ok()?;
        Some(theme::to_points(ctx, v))
    });
    ctx.data_mut(|d| d.insert_temp(pin_id(), at));
}

/// What was drawn last pass, for `status.render.cursor_info`.
static SHOWN: std::sync::Mutex<Option<(CursorInfo, usize)>> = std::sync::Mutex::new(None);

/// The box drawn last pass and how many boxes asked to be drawn.
pub fn shown_json() -> serde_json::Value {
    match SHOWN.lock().ok().and_then(|s| s.clone()) {
        Some((i, asked)) => {
            let mut v = i.json();
            v["asked"] = serde_json::json!(asked);
            v
        }
        None => serde_json::Value::Null,
    }
}

/// After every submitter: draw the winner.
pub fn draw(mut contexts: EguiContexts, flags: Res<super::UiFlags>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let items = take(ctx);
    let shown = (|| {
        let info = pick(&items)?;
        // [city-data] The map is covered.
        if flags.data_view || super::city_data::is_open(ctx) {
            return None;
        }
        // Over a window or a bar the pointer is not on the map (a remote
        // pin still shows).
        let pinned = pin(ctx);
        if pinned.is_none() && flags.pointer_over_ui {
            return None;
        }
        let at = pointer(ctx)?;
        paint(ctx, at, info);
        Some(info.clone())
    })();
    if let Ok(mut s) = SHOWN.lock() {
        *s = shown.map(|i| (i, items.len()));
    }
    Ok(())
}

/// The box: the title, its lines, a stripe for the verdict.
fn paint(ctx: &egui::Context, at: egui::Pos2, info: &CursorInfo) {
    const WRAP: f32 = 320.0;
    const PAD: egui::Vec2 = egui::vec2(10.0, 6.0);
    const GAP: f32 = 2.0;
    const STRIPE: f32 = 4.0;
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("cursor_info")));
    let title_col = match info.priority {
        Priority::Refusal => BAD_TEXT,
        Priority::Warning => AMBER,
        _ => theme::IVORY,
    };
    let title = painter.layout(info.title.clone(), egui::FontId::new(theme::body().size, egui::FontFamily::Proportional), title_col, WRAP);
    let weak = ctx.global_style().visuals.weak_text_color();
    let plain = ctx.global_style().visuals.text_color();
    let lines: Vec<_> = info
        .lines
        .iter()
        .map(|l| {
            let col = match l.tone {
                Tone::Plain => plain,
                Tone::Weak => weak,
                Tone::Good => theme::GOOD_BRIGHT,
                Tone::Bad => BAD_TEXT,
                Tone::Warn => theme::WARN,
                Tone::Rgb(r, g, b) => egui::Color32::from_rgb(r, g, b),
            };
            painter.layout(l.text.clone(), theme::small(), col, WRAP)
        })
        .collect();
    let w = lines.iter().map(|g| g.size().x).fold(title.size().x, f32::max);
    let h = title.size().y + lines.iter().map(|g| g.size().y + GAP).sum::<f32>();
    let size = egui::vec2(w, h) + PAD * 2.0 + egui::vec2(STRIPE, 0.0);
    let rect = place(at, size, ctx.content_rect());
    let style = ctx.global_style();
    let v = &style.visuals;
    painter.add(v.popup_shadow.as_shape(rect, 6.0));
    painter.rect(rect, 6.0, v.window_fill, v.window_stroke, egui::StrokeKind::Inside);
    if let Some(c) = info.stripe() {
        let s = egui::Rect::from_min_size(rect.min, egui::vec2(STRIPE, rect.height()));
        painter.rect_filled(s, egui::CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, c);
    }
    let mut y = rect.top() + PAD.y;
    let x = rect.left() + PAD.x + STRIPE;
    let th = title.size().y;
    painter.galley(egui::pos2(x, y), title, title_col);
    y += th;
    for g in lines {
        y += GAP;
        let gh = g.size().y;
        painter.galley(egui::pos2(x, y), g, plain);
        y += gh;
    }
}

/// The box's rectangle: below right of the point, flipped to its left or
/// above it where it would run off the screen, and kept on it.
pub fn place(at: egui::Pos2, size: egui::Vec2, screen: egui::Rect) -> egui::Rect {
    const OFF: f32 = 18.0;
    let x = if at.x + OFF + size.x > screen.right() - 4.0 { at.x - OFF - size.x } else { at.x + OFF };
    let y = if at.y + OFF + size.y > screen.bottom() - 4.0 { at.y - OFF - size.y } else { at.y + OFF };
    egui::Rect::from_min_size(egui::pos2(x.max(screen.left() + 4.0), y.max(screen.top() + 4.0)), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(p: Priority, t: &str) -> CursorInfo {
        CursorInfo::new("test", p, t, vec![])
    }

    #[test]
    fn the_strongest_box_wins_and_the_first_on_a_tie() {
        let items = vec![info(Priority::Inspect, "lot"), info(Priority::MapIcon, "outage"), info(Priority::Offer, "can go"), info(Priority::Refusal, "no"), info(Priority::Refusal, "no 2")];
        assert_eq!(pick(&items).map(|i| i.title.as_str()), Some("no"));
        assert_eq!(pick(&items[..3]).map(|i| i.title.as_str()), Some("can go"));
        assert_eq!(pick(&items[..2]).map(|i| i.title.as_str()), Some("outage"));
        assert!(pick(&[]).is_none());
        // The order of the list in the module's docs.
        let order = [Priority::Refusal, Priority::Warning, Priority::Offer, Priority::Editor, Priority::MapIcon, Priority::Inspect];
        assert!(order.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_box_flips_near_the_edges_and_stays_on_screen() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
        let size = egui::vec2(300.0, 100.0);
        let r = place(egui::pos2(100.0, 100.0), size, screen);
        assert_eq!(r.min, egui::pos2(118.0, 118.0));
        let r = place(egui::pos2(900.0, 750.0), size, screen);
        assert_eq!(r.min, egui::pos2(582.0, 632.0));
        assert!(screen.contains_rect(r));
    }

    #[test]
    fn submissions_last_one_pass() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx();
            submit(ctx, info(Priority::Offer, "a"));
            submit(ctx, info(Priority::Refusal, "b"));
            let items = take(ctx);
            assert_eq!(items.len(), 2);
            assert_eq!(pick(&items).map(|i| i.title.as_str()), Some("b"));
            assert!(take(ctx).is_empty(), "taken once");
            submit(ctx, info(Priority::Offer, "stale"));
        });
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx();
            assert!(take(ctx).is_empty(), "last pass's box is not drawn again");
        });
    }
}
