//! The world map: a slippy map of OSM tiles (Web Mercator) with the chosen
//! area drawn as its real square (the site's own Transverse Mercator square,
//! traced corner to corner, so it bends correctly far from the equator).
//!
//! Mouse: drag to pan, wheel to zoom about the pointer, click to put the
//! area there, drag the square to move it.

use crate::tiles::{TileKey, Tiles, MAX_ZOOM};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::collections::HashSet;
use wi_site::Area;

const TILE: f64 = 256.0;
const MAX_LAT: f64 = 85.051_128_78;

/// Latitude/longitude (degrees) to Web Mercator in 0..1 (y down).
pub fn merc(lat: f64, lon: f64) -> (f64, f64) {
    let lat = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let x = (lon + 180.0) / 360.0;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0;
    (x, y)
}

/// Web Mercator 0..1 back to latitude/longitude (longitude wrapped).
pub fn unmerc(x: f64, y: f64) -> (f64, f64) {
    let lon = x * 360.0 - 180.0;
    let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
    let n = std::f64::consts::PI * (1.0 - 2.0 * y);
    let lat = n.sinh().atan().to_degrees();
    (lat, lon)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    Pan,
    MoveArea,
}

pub struct MapView {
    /// Map centre, Web Mercator 0..1.
    pub center: (f64, f64),
    /// Fractional zoom level (0 = whole world in one 256 px tile).
    pub zoom: f64,
    drag: Option<DragMode>,
    /// Pointer position last frame, lat/lon.
    pub hover: Option<(f64, f64)>,
}

/// Another square to draw on the map: a saved place (green, with its
/// coordinates) or an area whose data is already downloaded (blue).
pub struct Mark {
    pub area: Area,
    pub saved: bool,
    pub label: String,
}

/// What the user did to the area this frame.
#[derive(Default)]
pub struct MapResult {
    /// A new area centre (click or dragging the square).
    pub new_center: Option<(f64, f64)>,
}

impl MapView {
    pub fn new(lat: f64, lon: f64, zoom: f64) -> Self {
        MapView { center: merc(lat, lon), zoom, drag: None, hover: None }
    }

    pub fn look_at(&mut self, lat: f64, lon: f64) {
        self.center = merc(lat, lon);
    }

    /// Zoom that fits a square of `size_m` metres in `px` pixels at `lat`.
    pub fn zoom_for(size_m: f64, px: f64, lat: f64) -> f64 {
        let m_per_px_z0 = 40_075_016.686 * lat.to_radians().cos() / TILE;
        (m_per_px_z0 * px / size_m).log2().clamp(1.0, MAX_ZOOM as f64 - 1.0)
    }

    fn world_px(&self) -> f64 {
        TILE * self.zoom.exp2()
    }

    fn to_screen(&self, rect: Rect, m: (f64, f64)) -> Pos2 {
        let s = self.world_px();
        let c = rect.center();
        Pos2::new(c.x + ((m.0 - self.center.0) * s) as f32, c.y + ((m.1 - self.center.1) * s) as f32)
    }

    fn to_merc(&self, rect: Rect, p: Pos2) -> (f64, f64) {
        let s = self.world_px();
        let c = rect.center();
        (self.center.0 + (p.x - c.x) as f64 / s, self.center.1 + (p.y - c.y) as f64 / s)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, tiles: &mut Tiles, area: &Area, marks: &[Mark]) -> MapResult {
        let mut out = MapResult::default();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(170, 211, 223));

        // Area outline in Web Mercator (needed for the drag test too).
        let outline = area_outline(area);

        // Input.
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let dz = scroll as f64 / 240.0 + (pinch as f64).log2();
            if dz != 0.0 {
                if let Some(p) = resp.hover_pos() {
                    let before = self.to_merc(rect, p);
                    self.zoom = (self.zoom + dz).clamp(1.0, MAX_ZOOM as f64);
                    let after = self.to_merc(rect, p);
                    self.center.0 += before.0 - after.0;
                    self.center.1 += before.1 - after.1;
                }
            }
        }
        if resp.drag_started() {
            let inside = resp.interact_pointer_pos().is_some_and(|p| {
                let pts: Vec<Pos2> = outline.iter().map(|&m| self.to_screen(rect, m)).collect();
                point_in_polygon(p, &pts)
            });
            self.drag = Some(if inside { DragMode::MoveArea } else { DragMode::Pan });
        }
        if resp.dragged() {
            match self.drag {
                Some(DragMode::MoveArea) => {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let m = self.to_merc(rect, p);
                        out.new_center = Some(unmerc(m.0, m.1.clamp(0.0, 1.0)));
                    }
                }
                _ => {
                    let d = resp.drag_delta();
                    let s = self.world_px();
                    self.center.0 -= d.x as f64 / s;
                    self.center.1 -= d.y as f64 / s;
                }
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let m = self.to_merc(rect, p);
                out.new_center = Some(unmerc(m.0, m.1.clamp(0.0, 1.0)));
            }
        }
        self.center.0 = self.center.0.rem_euclid(1.0);
        self.center.1 = self.center.1.clamp(0.0, 1.0);
        self.hover = resp.hover_pos().map(|p| {
            let m = self.to_merc(rect, p);
            unmerc(m.0, m.1.clamp(0.0, 1.0))
        });

        // Tiles.
        let level = (self.zoom.round() as i64).clamp(0, MAX_ZOOM as i64) as u8;
        let n = 1i64 << level;
        let tile_px = TILE * (self.zoom - level as f64).exp2();
        let s = self.world_px();
        let left = self.center.0 * s - rect.width() as f64 / 2.0;
        let top = self.center.1 * s - rect.height() as f64 / 2.0;
        let tx0 = (left / tile_px).floor() as i64;
        let tx1 = ((left + rect.width() as f64) / tile_px).floor() as i64;
        let ty0 = ((top / tile_px).floor() as i64).max(0);
        let ty1 = (((top + rect.height() as f64) / tile_px).floor() as i64).min(n - 1);
        let mut wanted = HashSet::new();
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                let key = TileKey { z: level, x: tx.rem_euclid(n) as u32, y: ty as u32 };
                let min = Pos2::new(rect.left() + (tx as f64 * tile_px - left) as f32, rect.top() + (ty as f64 * tile_px - top) as f32);
                let trect = Rect::from_min_size(min, Vec2::splat(tile_px as f32 + 0.5));
                wanted.insert(key);
                if let Some(tex) = tiles.get(key) {
                    painter.image(tex, trect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    // A coarser parent, stretched, while this one loads.
                    for up in 1..=4u8 {
                        if up > level {
                            break;
                        }
                        let pk = TileKey { z: level - up, x: key.x >> up, y: key.y >> up };
                        if let Some(tex) = tiles.peek(pk) {
                            let f = 1.0 / (1u32 << up) as f32;
                            let u0 = (key.x - (pk.x << up)) as f32 * f;
                            let v0 = (key.y - (pk.y << up)) as f32 * f;
                            painter.image(tex, trect, Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + f, v0 + f)), Color32::WHITE);
                            break;
                        }
                    }
                }
            }
        }
        tiles.end_frame(&wanted);

        // Downloaded areas (blue) under saved places (green).
        for saved in [false, true] {
            for m in marks.iter().filter(|m| m.saved == saved) {
                let pts: Vec<Pos2> = area_outline(&m.area).iter().map(|&p| self.to_screen(rect, unwrap_near(p, self.center.0))).collect();
                let bb = Rect::from_points(&pts);
                if !bb.intersects(rect) {
                    continue;
                }
                let (line, fill) = if saved {
                    (Stroke::new(2.0, Color32::from_rgb(20, 130, 60)), Color32::from_rgba_unmultiplied(30, 160, 80, 36))
                } else {
                    (Stroke::new(1.0, Color32::from_rgb(40, 90, 200)), Color32::from_rgba_unmultiplied(60, 110, 230, 18))
                };
                if bb.width() < 8.0 {
                    painter.circle_filled(bb.center(), if saved { 4.0 } else { 3.0 }, line.color);
                    continue;
                }
                painter.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
                painter.add(Shape::closed_line(pts, line));
                if saved && bb.width() > 90.0 {
                    let g = painter.layout_no_wrap(m.label.clone(), FontId::proportional(11.0), Color32::BLACK);
                    let lr = Rect::from_min_size(bb.left_top() + Vec2::new(3.0, 3.0), g.size() + Vec2::new(6.0, 2.0));
                    painter.rect_filled(lr, 2.0, Color32::from_rgba_unmultiplied(220, 245, 225, 220));
                    painter.galley(lr.min + Vec2::new(3.0, 1.0), g, Color32::BLACK);
                }
            }
        }

        // The far-land circle and the map square.
        let proj = area.projection();
        let far: Vec<Pos2> = (0..=96)
            .map(|k| {
                let a = k as f64 / 96.0 * std::f64::consts::TAU;
                let (lat, lon) = proj.to_geo(area.far_radius_m * a.cos(), area.far_radius_m * a.sin());
                self.to_screen(rect, unwrap_near(merc(lat, lon), self.center.0))
            })
            .collect();
        painter.add(Shape::line(far, Stroke::new(1.0, Color32::from_rgba_unmultiplied(40, 40, 120, 140))));
        let pts: Vec<Pos2> = outline.iter().map(|&m| self.to_screen(rect, unwrap_near(m, self.center.0))).collect();
        let bb = Rect::from_points(&pts);
        painter.add(Shape::convex_polygon(pts.clone(), Color32::from_rgba_unmultiplied(255, 80, 40, 40), Stroke::NONE));
        painter.add(Shape::closed_line(pts, Stroke::new(2.0, Color32::from_rgb(230, 50, 20))));
        let c = self.to_screen(rect, unwrap_near(merc(area.center_lat_deg, area.center_lon_deg), self.center.0));
        if bb.width() < 10.0 {
            painter.circle_stroke(c, 7.0, Stroke::new(2.0, Color32::from_rgb(230, 50, 20)));
        }
        painter.line_segment([c - Vec2::X * 5.0, c + Vec2::X * 5.0], Stroke::new(1.0, Color32::BLACK));
        painter.line_segment([c - Vec2::Y * 5.0, c + Vec2::Y * 5.0], Stroke::new(1.0, Color32::BLACK));

        // Readouts: pointer position, zoom, scale bar.
        let mut info = format!("zoom {:.1}", self.zoom);
        if let Some((lat, lon)) = self.hover {
            info = format!("{lat:.5}, {lon:.5}   {info}");
        }
        let font = FontId::proportional(12.0);
        let g = painter.layout_no_wrap(info, font.clone(), Color32::BLACK);
        let ir = Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 6.0), g.size() + Vec2::new(8.0, 4.0));
        painter.rect_filled(ir, 3.0, Color32::from_white_alpha(210));
        painter.galley(ir.min + Vec2::new(4.0, 2.0), g, Color32::BLACK);
        scale_bar(&painter, rect, self.zoom, unmerc(self.center.0, self.center.1).0);

        // Attribution (OSM tile policy: visible on the map, linked).
        let text = "© OpenStreetMap contributors";
        let g = painter.layout_no_wrap(text.into(), font, Color32::from_rgb(20, 60, 140));
        let ar = Rect::from_min_size(rect.right_bottom() - g.size() - Vec2::new(10.0, 6.0), g.size() + Vec2::new(8.0, 4.0));
        ui.put(
            ar,
            egui::Hyperlink::from_label_and_url(egui::RichText::new(text).size(12.0).background_color(Color32::from_white_alpha(220)), "https://www.openstreetmap.org/copyright"),
        );
        out
    }
}

/// The map square's outline in Web Mercator, 16 points per side.
fn area_outline(area: &Area) -> Vec<(f64, f64)> {
    let proj = area.projection();
    let h = area.size_m / 2.0;
    let mut pts = Vec::with_capacity(64);
    let corners = [(-h, -h), (h, -h), (h, h), (-h, h), (-h, -h)];
    for w in corners.windows(2) {
        for k in 0..16 {
            let t = k as f64 / 16.0;
            let (x, y) = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
            let (lat, lon) = proj.to_geo(x, y);
            pts.push(merc(lat, lon));
        }
    }
    pts
}

/// Shift a Mercator x by whole worlds to sit nearest `cx` (date line).
fn unwrap_near(m: (f64, f64), cx: f64) -> (f64, f64) {
    (m.0 - (m.0 - cx).round(), m.1)
}

fn point_in_polygon(p: Pos2, poly: &[Pos2]) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn scale_bar(painter: &egui::Painter, rect: Rect, zoom: f64, lat: f64) {
    let m_per_px = 40_075_016.686 * lat.to_radians().cos() / (TILE * zoom.exp2());
    let target = m_per_px * 120.0;
    let mag = 10f64.powf(target.log10().floor());
    let nice = [1.0, 2.0, 5.0, 10.0].iter().map(|f| f * mag).rfind(|&v| v <= target).unwrap_or(mag);
    let px = (nice / m_per_px) as f32;
    let label = if nice >= 1000.0 { format!("{:.0} km", nice / 1000.0) } else { format!("{nice:.0} m") };
    let base = rect.left_bottom() + Vec2::new(10.0, -12.0);
    let bg = Rect::from_min_max(base - Vec2::new(4.0, 18.0), base + Vec2::new(px + 4.0, 6.0));
    painter.rect_filled(bg, 3.0, Color32::from_white_alpha(200));
    let s = Stroke::new(2.0, Color32::BLACK);
    painter.line_segment([base, base + Vec2::X * px], s);
    painter.line_segment([base, base - Vec2::Y * 5.0], s);
    painter.line_segment([base + Vec2::X * px, base + Vec2::new(px, -5.0)], s);
    painter.text(base + Vec2::new(px / 2.0, -6.0), Align2::CENTER_BOTTOM, label, FontId::proportional(11.0), Color32::BLACK);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mercator_round_trip() {
        for &(lat, lon) in &[(0.0, 0.0), (22.3, 114.2), (-41.29, 174.78), (60.17, 24.94), (-33.9, -70.6)] {
            let (x, y) = merc(lat, lon);
            let (la, lo) = unmerc(x, y);
            assert!((la - lat).abs() < 1e-9 && (lo - lon).abs() < 1e-9, "{lat},{lon} -> {la},{lo}");
        }
        assert_eq!(merc(0.0, 0.0), (0.5, 0.5));
    }

    #[test]
    fn polygon_test() {
        let sq = [Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)];
        assert!(point_in_polygon(Pos2::new(5.0, 5.0), &sq));
        assert!(!point_in_polygon(Pos2::new(15.0, 5.0), &sq));
    }
}
