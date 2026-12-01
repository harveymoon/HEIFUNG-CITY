//! [r25-site] The Credits window: the open data a real-place city is made
//! from, each source's credit line as its licence asks for it (shown as
//! written in the site file). Opened from the Esc menu ("Credits…"), the
//! New Game screen shows the same lines before a city is started.

use bevy_egui::egui;
use nd_sim::landscape::site_info::SiteCredit;

use super::{hint, UiCtx, GOLD};

fn open_id() -> egui::Id {
    egui::Id::new("credits_open")
}

pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id()).unwrap_or(false))
}

pub fn set_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

/// One source after another: its name and version, its licence, and the
/// credit line word for word.
pub fn site_credits(ui: &mut egui::Ui, credits: &[SiteCredit]) {
    if credits.is_empty() {
        hint(ui, "This site file names no sources.");
    }
    for c in credits {
        ui.label(egui::RichText::new(format!("{} ({})", c.name, c.version)).small().strong());
        ui.label(egui::RichText::new(&c.line).small());
        ui.label(egui::RichText::new(format!("{} · {}", c.licence, c.url)).small().weak());
        ui.add_space(3.0);
    }
}

pub fn window(ctx: &egui::Context, p: &mut UiCtx) {
    if !is_open(ctx) {
        return;
    }
    let mut open = true;
    egui::Window::new(egui::RichText::new("Credits").color(GOLD)).id(egui::Id::new("credits_window")).open(&mut open).default_width(460.0).resizable(true).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
            ui.label(egui::RichText::new("HEIFUNG://CITY").color(GOLD).strong());
            match p.sim.world.landscape.site_ground() {
                Some(s) => {
                    ui.label(format!("This city stands on a real place: {} ({:.1} km of it).", s.label, s.size_m / 1000.0));
                    hint(ui, "Its ground, water, tree cover and climate were made from the open data below. The city, its people, companies and names are fictional.");
                    ui.separator();
                    site_credits(ui, &s.credits());
                }
                None => {
                    hint(ui, "This city stands on generated land: no outside data is in it. A city started on a real place (New game, Real place) lists its data sources here.");
                }
            }
        });
    });
    if !open {
        set_open(ctx, false);
    }
}
