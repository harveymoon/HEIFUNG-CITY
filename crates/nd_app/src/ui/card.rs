//! [r27-panes] The side pane's one design, shared by every card that opens
//! on the right of the map: the person pane, the inspector on a building,
//! a vehicle, a boat or anything else, the road card and the toll booth.
//!
//! Top to bottom every card reads the same:
//! 1. a **header**: the name (`title`), what it is in one plain line
//!    (`what`), and what it is doing now (`status`), with any alarm under
//!    it (`alert`);
//! 2. the **main actions** as one compact, wrapping row of buttons
//!    (`actions`);
//! 3. a few **key facts** as a two-column grid of words (`facts`);
//! 4. **sections** the player opens and closes (`section`): collapsing
//!    headers whose state is remembered per kind of card (a building's
//!    Money section stays shut on every building once shut), each with a
//!    short note beside its title so a shut section still says something.
//!
//! The pane is one window (`PANE_ID`, the old inspector id, shared by all
//! the cards since only one thing is selected at a time), so it keeps its
//! place and width from card to card. It opens `DEFAULT_W` wide (440
//! points), and its edges drag it wider or narrower (`MIN_W`..`MAX_W`); the
//! width is kept for the session in egui's memory and for the next run in
//! the settings file.

use bevy_egui::egui;

use super::theme::{self, GOLD, IVORY};

/// The pane's window id: the inspector's, shared by every side card.
pub const PANE_ID: &str = "inspector_window";
/// The width a side pane opens at the first time (points of content).
pub const DEFAULT_W: f32 = 440.0;
/// The narrowest the pane drags to: every card must fit without clipping.
pub const MIN_W: f32 = 360.0;
/// The widest it drags to.
pub const MAX_W: f32 = 760.0;
/// A fact's caption (the left column of the facts grid).
pub const CAPTION: egui::Color32 = egui::Color32::from_gray(165);
/// A secondary line: what something is, a section's note.
pub const SOFT: egui::Color32 = egui::Color32::from_gray(195);
/// What something is doing now (the header's status line).
pub const NOW: egui::Color32 = egui::Color32::from_rgb(120, 220, 255);

pub fn pane_id() -> egui::Id {
    egui::Id::new(PANE_ID)
}

/// The width the pane opens at: the one the player last dragged it to
/// (saved), else `DEFAULT_W`, never past the room the map has.
pub fn width(content: egui::Rect) -> f32 {
    let room = (content.width() * 0.5).max(MIN_W);
    theme::saved_pane_width().unwrap_or(DEFAULT_W).clamp(MIN_W, MAX_W.min(room))
}

/// The side pane's window, titled `title`, at the top right of the map
/// `content`: resizable sideways (its height follows the card), at most the
/// map's height. Show it with `show`, which adds the scroll and keeps the
/// width.
pub fn window<'a>(title: &str, content: egui::Rect, open: &'a mut bool) -> egui::Window<'a> {
    let w = width(content);
    egui::Window::new(egui::RichText::new(title).color(GOLD).strong())
        .id(pane_id())
        .open(open)
        .default_pos(egui::pos2(content.right() - w - 36.0, content.top() + 12.0))
        .default_width(w)
        .min_width(MIN_W)
        .max_width(MAX_W)
        .constrain_to(content)
        .max_height(content.height() - 24.0)
        .resizable([true, false])
}

/// Show a side pane: `window` with the card in a scroll as tall as the
/// map allows (a short card keeps a short window), then remember a width
/// the player dragged to.
pub fn show<R>(ctx: &egui::Context, title: &str, content: egui::Rect, open: &mut bool, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let mut inner_w = None;
    let r = window(title, content, open).show(ctx, |ui| {
        inner_w = Some(ui.available_width());
        let tall = (content.height() - 80.0).max(200.0);
        egui::ScrollArea::vertical().id_salt("side_pane_scroll").max_height(tall).min_scrolled_height(tall).auto_shrink([false, true]).show(ui, add).inner
    });
    if let Some(w) = inner_w {
        remember_width(ctx, w);
    }
    r.and_then(|r| r.inner)
}

/// Keep a width the player dragged the pane to: for the session at once,
/// in the settings file once the drag is over.
fn remember_width(ctx: &egui::Context, w: f32) {
    let w = w.round().clamp(MIN_W, MAX_W);
    let dirty = egui::Id::new("side_pane_width_unsaved");
    let dragging = ctx.input(|i| i.pointer.any_down());
    // The first frame of a newly opened pane measures before its width
    // settles: only a pane shown last frame too counts.
    let shown_before = ctx.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(egui::Order::Middle, pane_id())));
    if shown_before && (w - theme::saved_pane_width().unwrap_or(DEFAULT_W)).abs() >= 2.0 {
        theme::set_pane_width(w, false);
        ctx.data_mut(|d| d.insert_temp(dirty, true));
    }
    // Written to the settings file once, when the drag is over.
    if !dragging && ctx.data(|d| d.get_temp::<bool>(dirty)).unwrap_or(false) {
        ctx.data_mut(|d| d.remove::<bool>(dirty));
        if let Some(w) = theme::saved_pane_width() {
            theme::set_pane_width(w, true);
        }
    }
}

// ── the header ─────────────────────────────────────────────────────────────

/// The name: the biggest text on the card.
pub fn title(ui: &mut egui::Ui, name: &str) {
    ui.add(egui::Label::new(egui::RichText::new(name).font(theme::title()).color(IVORY).strong()).wrap());
}

/// The name with something at its right (a favourite star, a link).
pub fn title_with(ui: &mut egui::Ui, name: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(name).font(theme::title()).color(IVORY).strong()).wrap());
            });
        });
    });
}

/// What it is, in one plain line under the name.
pub fn what(ui: &mut egui::Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(text).color(SOFT)).wrap());
    }
}

/// What it is doing now: one line, larger, in the "now" colour (or `col`).
pub fn status(ui: &mut egui::Ui, text: &str, col: Option<egui::Color32>) {
    if !text.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(super::fmt::capitalise(text)).font(theme::lead()).color(col.unwrap_or(NOW)).strong()).wrap());
    }
}

/// An alarm under the header: on fire, evicted, cut off from the roads.
pub fn alert(ui: &mut egui::Ui, text: &str, col: egui::Color32) -> egui::Response {
    egui::Frame::new()
        .fill(col.gamma_multiply(0.12))
        .stroke(egui::Stroke::new(1.0, col.gamma_multiply(0.5)))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(egui::RichText::new(text).color(col).strong()).wrap());
        })
        .response
}

/// A quoted thought or remark, in italics.
pub fn quote(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(format!("“{text}”")).italics().color(egui::Color32::from_rgb(220, 190, 140))).wrap());
}

/// The main actions: one wrapping row of buttons.
pub fn actions<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(2.0);
    let r = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        add(ui)
    });
    ui.add_space(2.0);
    r.inner
}

/// A chip: a small coloured label in a rounded outline (a kind, a tier, a
/// district).
pub fn chips(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        add(ui);
    });
}

// ── the key facts ──────────────────────────────────────────────────────────

/// One row of the facts grid: a caption and its value (words, wrapped).
pub struct Fact {
    pub caption: String,
    pub value: egui::RichText,
    pub hover: Option<String>,
}

impl Fact {
    /// A value in plain words (ivory).
    pub fn new(caption: impl Into<String>, value: impl Into<String>) -> Self {
        Self::rich(caption, egui::RichText::new(value.into()).color(IVORY))
    }

    /// A value styled by the caller.
    pub fn rich(caption: impl Into<String>, value: egui::RichText) -> Self {
        Self { caption: caption.into(), value, hover: None }
    }

    /// A value in `col`.
    pub fn col(caption: impl Into<String>, value: impl Into<String>, col: egui::Color32) -> Self {
        Self::rich(caption, egui::RichText::new(value.into()).color(col))
    }

    pub fn hover(mut self, text: impl Into<String>) -> Self {
        self.hover = Some(text.into());
        self
    }
}

/// The key facts as a two-column grid: captions at the left, values in
/// words at the right, wrapping inside the pane.
pub fn facts(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, rows: Vec<Fact>) {
    if rows.is_empty() {
        return;
    }
    let cap_w = 84.0;
    egui::Grid::new(("card_facts", salt)).num_columns(2).spacing([10.0, 3.0]).min_col_width(cap_w).show(ui, |ui| {
        for f in rows {
            ui.label(egui::RichText::new(f.caption).color(CAPTION));
            let r = ui.add(egui::Label::new(f.value).wrap());
            if let Some(h) = f.hover {
                r.on_hover_text(h);
            }
            ui.end_row();
        }
    });
}

// ── the sections ───────────────────────────────────────────────────────────

/// A section the player opens and closes: `title` in the display face and
/// a short `note` beside it (what a shut section would tell), its state
/// remembered per `kind` of card and `key` of section (not per subject),
/// open the first time when `open`. Returns what `add` returns, when open.
pub fn section<R>(ui: &mut egui::Ui, kind: &str, key: &str, title: &str, note: &str, open: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    ui.add_space(3.0);
    let mut job = egui::text::LayoutJob::default();
    job.append(&title.to_uppercase(), 0.0, egui::TextFormat { font_id: theme::button(), color: GOLD, ..Default::default() });
    if !note.is_empty() {
        job.append(note, 8.0, egui::TextFormat { font_id: theme::small(), color: CAPTION, ..Default::default() });
    }
    job.wrap = egui::text::TextWrapping { max_rows: 1, break_anywhere: true, ..Default::default() };
    job.wrap.max_width = (ui.available_width() - 24.0).max(60.0);
    // (Laid out here: egui gives the text of a header all the length it wants,
    // and one long note made the whole card wider than its pane.)
    let head = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let r = egui::CollapsingHeader::new(head).id_salt(("card_section", kind, key)).default_open(open).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        add(ui)
    });
    r.body_returned
}

/// A sub-heading inside a section (small capitals in gold).
pub fn sub(ui: &mut egui::Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).small().strong().color(GOLD));
}

/// A line of figures inside a section: body size, wrapped.
pub fn line(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).color(IVORY)).wrap());
}

/// A softer line inside a section: an explanation, a footnote.
pub fn note(ui: &mut egui::Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(text).small().color(SOFT)).wrap());
    }
}

// ── words for numbers ──────────────────────────────────────────────────────

/// A mood (0..1) in a word.
pub fn mood_word(m: f32) -> &'static str {
    match m {
        m if m >= 0.8 => "happy",
        m if m >= 0.6 => "content",
        m if m >= 0.4 => "so-so",
        m if m >= 0.2 => "unhappy",
        _ => "miserable",
    }
}

/// A colour for a 0..1 where 1 is good.
pub fn good_col(v: f32) -> egui::Color32 {
    if v >= 0.6 {
        theme::GOOD
    } else if v >= 0.35 {
        theme::AMBER
    } else {
        theme::WARN
    }
}

/// How fed (satiety 0..1) in words.
pub fn fed_word(s: f32) -> &'static str {
    match s {
        s if s >= 0.6 => "well fed",
        s if s >= 0.3 => "peckish",
        _ => "hungry",
    }
}

/// A 0..1 condition in a word.
pub fn condition_word(c: f32) -> &'static str {
    match c {
        c if c >= 0.85 => "like new",
        c if c >= 0.6 => "good",
        c if c >= 0.4 => "worn",
        c if c >= 0.3 => "run down",
        _ => "dilapidated",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_cover_the_whole_range() {
        assert_eq!(mood_word(0.0), "miserable");
        assert_eq!(mood_word(0.5), "so-so");
        assert_eq!(mood_word(1.0), "happy");
        assert_eq!(fed_word(0.1), "hungry");
        assert_eq!(condition_word(0.95), "like new");
        assert_eq!(condition_word(0.1), "dilapidated");
    }

    #[test]
    fn the_pane_opens_wide_but_fits_the_map() {
        let big = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1000.0));
        let w = width(big);
        assert!((MIN_W..=MAX_W).contains(&w));
        // A narrow map (a small window or a huge UI scale): never under the minimum.
        let small = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 500.0));
        assert_eq!(width(small), MIN_W);
    }

    /// [r46-estates] The note beside a section's title is cut short where the
    /// card ends: who owns a building site, and why it is not for sale, made
    /// its card half as wide again as its pane.
    #[test]
    fn a_long_note_does_not_widen_the_card() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::fonts());
        let mut wide = 0.0;
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.allocate_ui(egui::vec2(400.0, 300.0), |ui| {
                    section(ui, "test", "place", "Place and land", &"somebody who owns it, ".repeat(20), false, |_| {});
                    wide = ui.min_rect().width();
                });
            });
        }
        assert!(wide > 200.0 && wide <= 400.0, "{wide} of 400");
    }
}
