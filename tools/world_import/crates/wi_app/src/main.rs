//! The world-select and preview app (egui/eframe, deliberately not Bevy).
//!
//! Lane **wi-app** fills this in. Layout today (stubs):
//! - left: the place (lat/lon, map size), buttons Fetch / Convert / Open;
//! - centre: the preview (to come: globe/map picker with OSM tiles under the
//!   tile policy, then the converted site's heights, water, trees);
//! - bottom: the credit lines of every source, always visible.
//!
//! A GUI app with no console: the window title names it, no console title.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use wi_site::{Area, Site, MAP_SIZES_M};

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("HEIFUNG world import").with_inner_size([1100.0, 760.0]), ..Default::default() };
    eframe::run_native("HEIFUNG world import", opts, Box::new(|_cc| Ok(Box::new(App::default()))))
}

struct App {
    lat: f64,
    lon: f64,
    size_m: f64,
    site: Option<Site>,
    status: String,
}

impl Default for App {
    fn default() -> Self {
        App { lat: 22.3, lon: 114.2, size_m: 10_800.0, site: None, status: "Pick a place.".into() }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::bottom("credits").show(ui, |ui| {
            ui.label(egui::RichText::new("Data credits").strong());
            for c in wi_site::credits::standard() {
                ui.small(&c.line);
            }
        });
        egui::Panel::left("place").default_size(260.0).show(ui, |ui| {
            ui.heading("Place");
            ui.add(egui::DragValue::new(&mut self.lat).range(-85.0..=85.0).speed(0.01).prefix("lat "));
            ui.add(egui::DragValue::new(&mut self.lon).range(-180.0..=180.0).speed(0.01).prefix("lon "));
            ui.horizontal(|ui| {
                for s in MAP_SIZES_M {
                    ui.selectable_value(&mut self.size_m, s, format!("{:.1} km", s / 1000.0));
                }
            });
            let area = Area::new(self.lat, self.lon, self.size_m);
            ui.label(area.label());
            ui.separator();
            if ui.button("Fetch").clicked() {
                let req = wi_fetch::FetchRequest::new(area.clone());
                self.status = match wi_fetch::fetch(&req, &wi_fetch::cache::Cache::from_env()) {
                    Ok(_) => "Fetched.".into(),
                    Err(e) => format!("{e}"),
                };
            }
            if ui.button("Synthetic preview").clicked() {
                self.site = Some(wi_convert::synthetic(&Area::new(self.lat, self.lon, 3600.0)));
                self.status = "Synthetic site (made up, not real data).".into();
            }
            ui.separator();
            ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ui, |ui| match &self.site {
            None => {
                ui.centered_and_justified(|ui| ui.label("The map picker and preview go here (lane wi-app)."));
            }
            Some(site) => {
                let r = wi_convert::checks::check(site);
                ui.heading(&site.name);
                ui.label(format!(
                    "Climate {} ({}), dry land {:.0}%, {} lakes, {} rivers",
                    site.climate.koppen_code,
                    site.climate.group(),
                    r.dry_share * 100.0,
                    site.lakes.len(),
                    site.rivers.len()
                ));
                for w in &r.warnings {
                    ui.colored_label(egui::Color32::YELLOW, w);
                }
            }
        });
    }
}
