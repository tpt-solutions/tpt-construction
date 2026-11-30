// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Geospatial coordinate handling for construction sites.
//!
//! Provides coordinate reference systems, geographic (lat/long/elevation)
//! coordinates, a local site grid (east/north/elevation), datums, and the
//! transform between a project's local grid and WGS84 via a small-area tangent
//! plane approximation suitable for site and corridor work.

use serde::{Deserialize, Serialize};

/// Mean Earth radius in metres (WGS84 mean).
const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// A coordinate reference system, identified by EPSG code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crs {
    /// EPSG numeric code (e.g. 4326 for WGS84).
    pub epsg: u32,
    /// Human-readable name. A `Cow` keeps the `const` constructors while still
    /// letting `Deserialize` read names from runtime input.
    pub name: std::borrow::Cow<'static, str>,
}

impl Crs {
    /// WGS84 geographic CRS (EPSG:4326).
    pub const WGS84: Crs = Crs {
        epsg: 4326,
        name: std::borrow::Cow::Borrowed("WGS 84"),
    };
    /// Web Mercator (EPSG:3857).
    pub const WEB_MERCATOR: Crs = Crs {
        epsg: 3857,
        name: std::borrow::Cow::Borrowed("WGS 84 / Pseudo-Mercator"),
    };
    /// Build a CRS from an EPSG code.
    pub fn from_epsg(epsg: u32) -> Self {
        Self {
            epsg,
            name: std::borrow::Cow::Borrowed("custom"),
        }
    }
}

/// A geographic position: latitude, longitude (degrees) and elevation (metres).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeographicCoordinate {
    /// Latitude in decimal degrees.
    pub latitude: f64,
    /// Longitude in decimal degrees.
    pub longitude: f64,
    /// Elevation in metres above the datum.
    pub elevation: f64,
}

/// A position in a project's local grid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalGridCoordinate {
    /// Easting in metres from the grid origin.
    pub east: f64,
    /// Northing in metres from the grid origin.
    pub north: f64,
    /// Elevation in metres above the datum.
    pub elevation: f64,
}

/// A vertical/horizontal reference datum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Datum {
    /// World Geodetic System 1984.
    Wgs84,
    /// North American Datum 1983.
    Nad83,
    /// Ordnance Survey Great Britain.
    Osgb36,
    /// A project-specific local datum.
    Local,
}

/// The origin and orientation of a project's local grid, anchored to a
/// geographic point. Rotation is clockwise from grid north (degrees).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteDatum {
    /// Datum convention in use.
    pub datum: Datum,
    /// Geographic origin of the grid.
    pub origin: GeographicCoordinate,
    /// Grid rotation in degrees (clockwise from true north).
    pub rotation_deg: f64,
}

impl SiteDatum {
    /// Build a site datum at `origin` with no rotation.
    pub fn new(origin: GeographicCoordinate) -> Self {
        Self {
            datum: Datum::Local,
            origin,
            rotation_deg: 0.0,
        }
    }

    /// Set the grid rotation.
    pub fn with_rotation(mut self, rotation_deg: f64) -> Self {
        self.rotation_deg = rotation_deg;
        self
    }

    /// Transform a geographic coordinate into the local grid.
    pub fn to_local(&self, geo: GeographicCoordinate) -> LocalGridCoordinate {
        let lat0 = self.origin.latitude.to_radians();
        let d_lat = (geo.latitude - self.origin.latitude).to_radians();
        let d_lon = (geo.longitude - self.origin.longitude).to_radians();
        // Tangent-plane east/north (metres).
        let north_0 = EARTH_RADIUS_M * d_lat;
        let east_0 = EARTH_RADIUS_M * d_lon * lat0.cos();
        // Project onto grid axes rotated clockwise by the grid rotation.
        let r = self.rotation_deg.to_radians();
        let east = east_0 * r.cos() - north_0 * r.sin();
        let north = east_0 * r.sin() + north_0 * r.cos();
        LocalGridCoordinate {
            east,
            north,
            elevation: geo.elevation - self.origin.elevation,
        }
    }

    /// Transform a local grid coordinate back to geographic.
    pub fn to_geo(&self, local: LocalGridCoordinate) -> GeographicCoordinate {
        let r = self.rotation_deg.to_radians();
        let east_0 = local.east * r.cos() + local.north * r.sin();
        let north_0 = -local.east * r.sin() + local.north * r.cos();
        let lat0 = self.origin.latitude.to_radians();
        let d_lat = north_0 / EARTH_RADIUS_M;
        let d_lon = east_0 / (EARTH_RADIUS_M * lat0.cos());
        GeographicCoordinate {
            latitude: self.origin.latitude + d_lat.to_degrees(),
            longitude: self.origin.longitude + d_lon.to_degrees(),
            elevation: local.elevation + self.origin.elevation,
        }
    }
}

/// A survey grid line definition for staking (e.g. grid A / grid 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridLine {
    /// Label, e.g. `A` or `10`.
    pub label: String,
    /// Whether the line runs north–south (true) or east–west (false).
    pub north_south: bool,
    /// Coordinate of the line: easting if north–south, northing if east–west.
    pub position: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROTATIONS: [f64; 8] = [-720.0, -45.5, 0.0, 37.5, 90.0, 123.4, 359.9, 1000.0];

    fn geo(latitude: f64, longitude: f64, elevation: f64) -> GeographicCoordinate {
        GeographicCoordinate {
            latitude,
            longitude,
            elevation,
        }
    }

    fn site(rotation_deg: f64) -> SiteDatum {
        SiteDatum::new(geo(40.0, -75.0, 10.0)).with_rotation(rotation_deg)
    }

    /// Great-circle distance on the same sphere the transform uses.
    fn haversine_m(a: GeographicCoordinate, b: GeographicCoordinate) -> f64 {
        let (p1, p2) = (a.latitude.to_radians(), b.latitude.to_radians());
        let d_phi = p2 - p1;
        let d_lambda = (b.longitude - a.longitude).to_radians();
        let h = (d_phi / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (d_lambda / 2.0).sin().powi(2);
        2.0 * EARTH_RADIUS_M * h.sqrt().asin()
    }

    #[test]
    fn round_trip_local_geo() {
        let datum = SiteDatum::new(GeographicCoordinate {
            latitude: 40.0,
            longitude: -75.0,
            elevation: 10.0,
        });
        let geo = GeographicCoordinate {
            latitude: 40.0009,
            longitude: -74.9987,
            elevation: 12.5,
        };
        let local = datum.to_local(geo);
        let back = datum.to_geo(local);
        assert!((back.latitude - geo.latitude).abs() < 1e-6);
        assert!((back.longitude - geo.longitude).abs() < 1e-6);
        assert!((back.elevation - geo.elevation).abs() < 1e-9);
        assert!((local.elevation - 2.5).abs() < 1e-9);
    }

    #[test]
    fn rotation_identity_at_origin() {
        let datum = SiteDatum::new(GeographicCoordinate {
            latitude: 0.0,
            longitude: 0.0,
            elevation: 0.0,
        })
        .with_rotation(30.0);
        // A point due east should map to a rotated local coordinate.
        let local = datum.to_local(GeographicCoordinate {
            latitude: 0.0,
            longitude: 0.01,
            elevation: 0.0,
        });
        assert!(local.east > 0.0);
    }

    #[test]
    fn origin_maps_to_local_zero_for_any_rotation() {
        for rotation in ROTATIONS {
            let local = site(rotation).to_local(geo(40.0, -75.0, 10.0));
            assert!(local.east.abs() < 1e-12, "rotation {rotation}");
            assert!(local.north.abs() < 1e-12, "rotation {rotation}");
            assert!(local.elevation.abs() < 1e-12, "rotation {rotation}");
        }
    }

    #[test]
    fn one_degree_of_latitude_is_about_111_km() {
        let datum = SiteDatum::new(geo(0.0, 0.0, 0.0));
        let local = datum.to_local(geo(1.0, 0.0, 0.0));
        // Mean-radius arc length: R * pi / 180.
        assert!((local.north - 111_195.08).abs() < 0.01, "{}", local.north);
        assert!(local.east.abs() < 1e-6);
    }

    #[test]
    fn one_degree_of_longitude_shrinks_with_latitude() {
        let equator = SiteDatum::new(geo(0.0, 0.0, 0.0)).to_local(geo(0.0, 1.0, 0.0));
        assert!((equator.east - 111_195.08).abs() < 0.01, "{}", equator.east);
        // At 60 degrees the parallel is half as long: cos(60) = 0.5.
        let sixty = SiteDatum::new(geo(60.0, 0.0, 0.0)).to_local(geo(60.0, 1.0, 0.0));
        assert!((sixty.east - 55_597.54).abs() < 0.01, "{}", sixty.east);
        assert!(sixty.north.abs() < 1e-6);
    }

    #[test]
    fn elevation_is_relative_to_origin_and_can_be_negative() {
        let datum = site(0.0);
        let below = datum.to_local(geo(40.0, -75.0, 4.0));
        assert!((below.elevation + 6.0).abs() < 1e-12);
        let back = datum.to_geo(below);
        assert!((back.elevation - 4.0).abs() < 1e-12);
    }

    #[test]
    fn grid_north_is_clockwise_from_true_north() {
        // At 90 degrees grid north points due east, so a point due east of the
        // origin lies on the grid north axis: no grid-east, about 11.12 m north.
        let datum = SiteDatum::new(geo(0.0, 0.0, 0.0)).with_rotation(90.0);
        let local = datum.to_local(geo(0.0, 0.0001, 0.0));
        assert!(local.east.abs() < 1e-6, "{}", local.east);
        assert!((local.north - 11.1195).abs() < 1e-3, "{}", local.north);
    }

    #[test]
    fn to_geo_of_known_local_offset() {
        let datum = SiteDatum::new(geo(0.0, 0.0, 0.0));
        let back = datum.to_geo(LocalGridCoordinate {
            east: 0.0,
            north: 111_195.08,
            elevation: 0.0,
        });
        assert!((back.latitude - 1.0).abs() < 1e-7, "{}", back.latitude);
        assert!(back.longitude.abs() < 1e-9);
    }

    #[test]
    fn geo_local_geo_round_trips_for_all_rotations() {
        let offsets = [(-0.05, -0.05), (-0.001, 0.002), (0.0, 0.0), (0.03, -0.04)];
        for rotation in ROTATIONS {
            let datum = site(rotation);
            for (dlat, dlon) in offsets {
                let original = geo(40.0 + dlat, -75.0 + dlon, 11.25);
                let back = datum.to_geo(datum.to_local(original));
                assert!((back.latitude - original.latitude).abs() < 1e-9);
                assert!((back.longitude - original.longitude).abs() < 1e-9);
                assert!((back.elevation - original.elevation).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn local_geo_local_round_trips_for_all_rotations() {
        let points = [
            (0.0, 0.0),
            (1500.0, -320.0),
            (-4200.5, 9000.25),
            (12.0, 7.0),
        ];
        for rotation in ROTATIONS {
            let datum = site(rotation);
            for (east, north) in points {
                let local = LocalGridCoordinate {
                    east,
                    north,
                    elevation: 3.0,
                };
                let back = datum.to_local(datum.to_geo(local));
                assert!((back.east - east).abs() < 1e-6, "rotation {rotation}");
                assert!((back.north - north).abs() < 1e-6, "rotation {rotation}");
                assert!((back.elevation - 3.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn rotation_preserves_distance_from_origin() {
        let target = geo(40.004, -74.996, 10.0);
        let unrotated = site(0.0).to_local(target);
        let base = unrotated.east.hypot(unrotated.north);
        for rotation in ROTATIONS {
            let local = site(rotation).to_local(target);
            let dist = local.east.hypot(local.north);
            assert!((dist - base).abs() < 1e-6, "rotation {rotation}");
        }
    }

    #[test]
    fn full_turn_rotation_matches_unrotated_grid() {
        let target = geo(40.002, -74.998, 10.0);
        let a = site(0.0).to_local(target);
        let b = site(360.0).to_local(target);
        assert!((a.east - b.east).abs() < 1e-6);
        assert!((a.north - b.north).abs() < 1e-6);
    }

    #[test]
    fn site_scale_distance_agrees_with_haversine() {
        let origin = geo(40.0, -75.0, 0.0);
        let target = geo(40.001, -74.999, 0.0);
        let local = SiteDatum::new(origin).to_local(target);
        let planar = local.east.hypot(local.north);
        let great_circle = haversine_m(origin, target);
        assert!(
            ((planar - great_circle) / great_circle).abs() < 1e-4,
            "planar {planar} vs great circle {great_circle}"
        );
    }

    #[test]
    fn crs_constants_carry_epsg_codes() {
        assert_eq!(Crs::WGS84.epsg, 4326);
        assert_eq!(Crs::WEB_MERCATOR.epsg, 3857);
        let british = Crs::from_epsg(27700);
        assert_eq!(british.epsg, 27700);
        assert_eq!(british.name, "custom");
    }

    #[test]
    fn datum_serializes_as_snake_case() {
        assert_eq!(serde_json::to_string(&Datum::Wgs84).unwrap(), "\"wgs84\"");
        assert_eq!(serde_json::to_string(&Datum::Nad83).unwrap(), "\"nad83\"");
        assert_eq!(serde_json::to_string(&Datum::Osgb36).unwrap(), "\"osgb36\"");
        let back: Datum = serde_json::from_str("\"local\"").unwrap();
        assert_eq!(back, Datum::Local);
        assert!(serde_json::from_str::<Datum>("\"mars\"").is_err());
    }

    #[test]
    fn site_datum_serde_round_trip() {
        let datum = SiteDatum {
            datum: Datum::Nad83,
            origin: geo(40.0, -75.0, 10.0),
            rotation_deg: 12.5,
        };
        let json = serde_json::to_string(&datum).unwrap();
        let back: SiteDatum = serde_json::from_str(&json).unwrap();
        assert_eq!(back, datum);
    }

    #[test]
    fn coordinate_and_grid_line_serde_round_trips() {
        let g = geo(-33.86, 151.21, 39.5);
        let g_back: GeographicCoordinate =
            serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(g_back, g);

        let l = LocalGridCoordinate {
            east: -4200.5,
            north: 9000.25,
            elevation: 3.0,
        };
        let l_back: LocalGridCoordinate =
            serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(l_back, l);

        let line = GridLine {
            label: "10".to_string(),
            north_south: false,
            position: 1234.5,
        };
        let line_back: GridLine =
            serde_json::from_str(&serde_json::to_string(&line).unwrap()).unwrap();
        assert_eq!(line_back, line);
    }

    #[test]
    fn crs_serializes_epsg_and_name() {
        let json = serde_json::to_string(&Crs::WGS84).unwrap();
        assert_eq!(json, r#"{"epsg":4326,"name":"WGS 84"}"#);
    }

    #[test]
    fn deserialization_rejects_missing_coordinate_fields() {
        let json = r#"{"latitude":40.0,"longitude":-75.0}"#;
        assert!(serde_json::from_str::<GeographicCoordinate>(json).is_err());
    }
}
