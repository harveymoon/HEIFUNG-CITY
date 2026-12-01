//! The local projection: geographic WGS84 latitude/longitude to flat local
//! metres around the site centre.
//!
//! # The math (exact definition; every reader must use this)
//!
//! Transverse Mercator on the WGS84 ellipsoid (a = 6 378 137 m,
//! f = 1/298.257 223 563), central meridian = the site's centre longitude,
//! scale factor k0 = 1, no false easting/northing, evaluated with the Krüger
//! series to sixth order in the third flattening n = f / (2 - f) (Karney 2011,
//! "Transverse Mercator with an accuracy of a few nanometers"; error far below
//! 1 mm within a few hundred km of the central meridian).
//!
//! Then the local frame is shifted so the site centre is the origin:
//!
//! ```text
//! x = E(lat, lon - lon0)                 metres east
//! y = N(lat, lon - lon0) - N(lat0, 0)    metres north
//! ```
//!
//! Grid north is true north along the central meridian, which runs through
//! the centre; at 20 km off-centre the meridian convergence is below 0.2°
//! at mid latitudes. Distances are true to better than 1 in 200 000 inside a
//! 20 km radius (scale error ~ x² / 2R²). The game's ground frame is the same:
//! `Vec2(x, y)`, x east, y north, origin at the map centre.
//!
//! Forward, with e = sqrt(f (2 - f)), λ = lon - lon0:
//! ```text
//! t  = sinh(atanh(sin φ) - e·atanh(e·sin φ))     (tan of conformal latitude)
//! ξ' = atan2(t, cos λ),   η' = atanh(sin λ / sqrt(1 + t²))
//! ξ  = ξ' + Σ_j α_j sin(2jξ') cosh(2jη')
//! η  = η' + Σ_j α_j cos(2jξ') sinh(2jη')
//! E  = k0·A·η,   N = k0·A·ξ,   A = a/(1+n)·(1 + n²/4 + n⁴/64 + n⁶/256)
//! ```
//! The inverse uses the β series and a Newton solve from conformal to
//! geodetic latitude (see [`LocalTm::to_geo`]).

use serde::{Deserialize, Serialize};

/// WGS84 semi-major axis, metres.
pub const WGS84_A: f64 = 6_378_137.0;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// How the site's flat metres relate to the globe. One kind today.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Projection {
    /// Transverse Mercator on WGS84 centred on the site (see the module docs).
    LocalTransverseMercator { k0: f64 },
}

impl Default for Projection {
    fn default() -> Self {
        Projection::LocalTransverseMercator { k0: 1.0 }
    }
}

/// A ready-to-use local Transverse Mercator around one centre.
#[derive(Clone, Debug)]
pub struct LocalTm {
    lat0: f64,
    lon0: f64,
    k0: f64,
    e: f64,
    a_rect: f64,
    alpha: [f64; 6],
    beta: [f64; 6],
    n0: f64,
}

impl LocalTm {
    pub fn new(center_lat_deg: f64, center_lon_deg: f64) -> Self {
        Self::with_scale(center_lat_deg, center_lon_deg, 1.0)
    }

    pub fn from_projection(p: Projection, center_lat_deg: f64, center_lon_deg: f64) -> Self {
        match p {
            Projection::LocalTransverseMercator { k0 } => Self::with_scale(center_lat_deg, center_lon_deg, k0),
        }
    }

    pub fn with_scale(center_lat_deg: f64, center_lon_deg: f64, k0: f64) -> Self {
        let f = WGS84_F;
        let n = f / (2.0 - f);
        let (n2, n3, n4, n5, n6) = (n * n, n.powi(3), n.powi(4), n.powi(5), n.powi(6));
        let a_rect = WGS84_A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0);
        let alpha = [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0 - 127.0 * n5 / 288.0 + 7891.0 * n6 / 37800.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0 + 281.0 * n5 / 630.0 - 1983433.0 * n6 / 1935360.0,
            61.0 * n3 / 240.0 - 103.0 * n4 / 140.0 + 15061.0 * n5 / 26880.0 + 167603.0 * n6 / 181440.0,
            49561.0 * n4 / 161280.0 - 179.0 * n5 / 168.0 + 6601661.0 * n6 / 7257600.0,
            34729.0 * n5 / 80640.0 - 3418889.0 * n6 / 1995840.0,
            212378941.0 * n6 / 319334400.0,
        ];
        let beta = [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0 - 81.0 * n5 / 512.0 + 96199.0 * n6 / 604800.0,
            n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0 + 46.0 * n5 / 105.0 - 1118711.0 * n6 / 3870720.0,
            17.0 * n3 / 480.0 - 37.0 * n4 / 840.0 - 209.0 * n5 / 4480.0 + 5569.0 * n6 / 90720.0,
            4397.0 * n4 / 161280.0 - 11.0 * n5 / 504.0 - 830251.0 * n6 / 7257600.0,
            4583.0 * n5 / 161280.0 - 108847.0 * n6 / 3991680.0,
            20648693.0 * n6 / 638668800.0,
        ];
        let e = (f * (2.0 - f)).sqrt();
        let mut p = LocalTm { lat0: center_lat_deg, lon0: center_lon_deg, k0, e, a_rect, alpha, beta, n0: 0.0 };
        p.n0 = p.tm(center_lat_deg.to_radians(), 0.0).1;
        p
    }

    pub fn center(&self) -> (f64, f64) {
        (self.lat0, self.lon0)
    }

    /// Plain TM (E, N) for latitude φ and longitude offset λ, radians.
    fn tm(&self, phi: f64, lam: f64) -> (f64, f64) {
        let e = self.e;
        let s = phi.sin();
        let t = (s.atanh() - e * (e * s).atanh()).sinh();
        let xi_p = t.atan2(lam.cos());
        let eta_p = (lam.sin() / (1.0 + t * t).sqrt()).atanh();
        let (mut xi, mut eta) = (xi_p, eta_p);
        for (j, a) in self.alpha.iter().enumerate() {
            let k = 2.0 * (j as f64 + 1.0);
            xi += a * (k * xi_p).sin() * (k * eta_p).cosh();
            eta += a * (k * xi_p).cos() * (k * eta_p).sinh();
        }
        (self.k0 * self.a_rect * eta, self.k0 * self.a_rect * xi)
    }

    /// Latitude/longitude in degrees to local metres (x east, y north).
    pub fn to_local(&self, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
        let mut dl = lon_deg - self.lon0;
        dl = (dl + 540.0).rem_euclid(360.0) - 180.0;
        let (e, n) = self.tm(lat_deg.to_radians(), dl.to_radians());
        (e, n - self.n0)
    }

    /// Local metres back to latitude/longitude in degrees.
    pub fn to_geo(&self, x: f64, y: f64) -> (f64, f64) {
        let xi = (y + self.n0) / (self.k0 * self.a_rect);
        let eta = x / (self.k0 * self.a_rect);
        let (mut xi_p, mut eta_p) = (xi, eta);
        for (j, b) in self.beta.iter().enumerate() {
            let k = 2.0 * (j as f64 + 1.0);
            xi_p -= b * (k * xi).sin() * (k * eta).cosh();
            eta_p -= b * (k * xi).cos() * (k * eta).sinh();
        }
        // Conformal latitude tangent, then Newton to the geodetic one.
        let tau_c = xi_p.sin() / (eta_p.sinh().powi(2) + xi_p.cos().powi(2)).sqrt();
        let e = self.e;
        let e2 = e * e;
        let mut tau = tau_c;
        for _ in 0..8 {
            let s1 = (1.0 + tau * tau).sqrt();
            let sigma = (e * (e * tau / s1).atanh()).sinh();
            let tau_p = tau * (1.0 + sigma * sigma).sqrt() - sigma * s1;
            let d = (1.0 - e2) * (1.0 + tau_p * tau_p).sqrt() * s1 / (1.0 + (1.0 - e2) * tau * tau);
            let step = (tau_c - tau_p) / d;
            tau += step;
            if step.abs() < 1e-15 {
                break;
            }
        }
        let lat = tau.atan().to_degrees();
        let lam = eta_p.sinh().atan2(xi_p.cos()).to_degrees();
        let mut lon = self.lon0 + lam;
        lon = (lon + 540.0).rem_euclid(360.0) - 180.0;
        (lat, lon)
    }

    /// Geographic bounds (south, west, north, east in degrees) of the local
    /// square `[-half, half]²`, found by walking its edges. Fetchers ask
    /// sources for this box (plus their own margin).
    pub fn geo_bounds(&self, half_m: f64) -> GeoBounds {
        let mut b = GeoBounds { south: 90.0, west: 180.0, north: -90.0, east: -180.0 };
        let steps = 32;
        for k in 0..=steps {
            let t = -half_m + 2.0 * half_m * k as f64 / steps as f64;
            for (x, y) in [(t, -half_m), (t, half_m), (-half_m, t), (half_m, t)] {
                let (lat, lon) = self.to_geo(x, y);
                b.south = b.south.min(lat);
                b.north = b.north.max(lat);
                // Relative to the centre so the antimeridian does not wrap.
                let rel = (lon - self.lon0 + 540.0).rem_euclid(360.0) - 180.0;
                b.west = b.west.min(self.lon0 + rel);
                b.east = b.east.max(self.lon0 + rel);
            }
        }
        b
    }
}

/// A latitude/longitude box in degrees. `west` may be below -180 or `east`
/// above 180 when the box crosses the antimeridian.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoBounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meridian_arc_one_degree() {
        // Equator to 1°N along a meridian: 110 574.389 m on WGS84.
        let p = LocalTm::new(0.0, 0.0);
        let (x, y) = p.to_local(1.0, 0.0);
        assert!(x.abs() < 1e-9);
        assert!((y - 110_574.389).abs() < 0.01, "{y}");
    }

    #[test]
    fn matches_proj() {
        // Reference values from PROJ (pyproj 2026): UTM 31N, k0 0.9996,
        // false easting 500 km: 52N 4E.
        let p = LocalTm::with_scale(0.0, 3.0, 0.9996);
        let (x, y) = p.to_local(52.0, 4.0);
        assert!((x + 500_000.0 - 568_649.704_9).abs() < 0.001, "{x}");
        assert!((y - 5_761_510.316_6).abs() < 0.001, "{y}");
        // The site frame itself: +proj=tmerc +lat_0=22.3 +lon_0=114.2 +k=1.
        let p = LocalTm::new(22.3, 114.2);
        let (x, y) = p.to_local(22.25, 114.3);
        assert!((x - 10_308.021_6).abs() < 0.001 && (y + 5_533.294_0).abs() < 0.001, "{x} {y}");
        let (x, y) = p.to_local(22.5, 114.0);
        assert!((x + 20_579.279_7).abs() < 0.001 && (y - 22_160.887_2).abs() < 0.001, "{x} {y}");
    }

    #[test]
    fn round_trip_is_sub_millimetre() {
        for &(lat0, lon0) in &[(22.3, 114.2), (-41.29, 174.78), (64.1, -21.9), (0.0, 179.99), (51.5, -0.12)] {
            let p = LocalTm::new(lat0, lon0);
            assert_eq!(p.to_local(lat0, lon0), (0.0, 0.0));
            for &(x, y) in &[(0.0, 0.0), (7800.0, -7800.0), (-20_000.0, 20_000.0), (1234.5, 678.9)] {
                let (lat, lon) = p.to_geo(x, y);
                let (x2, y2) = p.to_local(lat, lon);
                assert!((x - x2).abs() < 1e-3 && (y - y2).abs() < 1e-3, "{lat0},{lon0}: {x},{y} -> {x2},{y2}");
            }
        }
    }

    #[test]
    fn bounds_cover_the_square() {
        let p = LocalTm::new(22.3, 114.2);
        let b = p.geo_bounds(5400.0);
        assert!(b.south < 22.3 && b.north > 22.3 && b.west < 114.2 && b.east > 114.2);
        // ~10.8 km is ~0.097° of latitude.
        assert!(((b.north - b.south) - 0.0975).abs() < 0.002, "{b:?}");
    }
}
