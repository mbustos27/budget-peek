//! What a drive to the stores costs: the car, the gas price, the start and the branches nearby, all from a file the person
//! wrote. The page gets the distances between them, never where the start is.

use crate::store;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "trip.json";
/// Streets wind, so a drive is taken as this much longer than the straight line.
const WINDING: f64 = 1.3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The store's name, as the prices have it.
    pub store: String,
    /// The branch's address.
    #[serde(default)]
    pub at: String,
    /// Latitude and longitude.
    pub point: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trip {
    #[serde(default)]
    pub car: String,
    /// Miles per gallon.
    pub mpg: f64,
    /// Dollars per gallon.
    pub gas: f64,
    pub gas_on: NaiveDate,
    /// Such as "average of 12 stations nearby".
    #[serde(default)]
    pub gas_from: String,
    pub start: [f64; 2],
    pub places: Vec<Place>,
}

#[derive(Debug, Serialize)]
pub struct Stop {
    pub store: String,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct View {
    pub car: String,
    pub mpg: f64,
    pub gas: f64,
    pub gas_on: NaiveDate,
    pub gas_from: String,
    pub places: Vec<Stop>,
    /// Road miles from each to each, estimated. The start is first, then the places in order.
    pub miles: Vec<Vec<f64>>,
    pub minutes: Vec<Vec<f64>>,
}

pub fn load(dir: &Path) -> Result<Option<Trip>, String> {
    store::read_json(&dir.join(FILE))
}

pub fn save(dir: &Path, t: &Trip, today: NaiveDate) -> Result<(), String> {
    let within = |p: &[f64; 2]| p[0].abs() <= 90.0 && p[1].abs() <= 180.0;
    if !(t.mpg > 0.0 && t.mpg <= 500.0) || !(t.gas > 0.0 && t.gas < 100.0) {
        return Err("A trip needs miles per gallon above 0, and a gas price above $0 and under $100.".into());
    }
    if t.gas_on > today {
        return Err("The gas price is from a day that has not come yet.".into());
    }
    if t.places.is_empty() || t.places.len() > 12 || t.places.iter().any(|p| p.store.trim().is_empty()) {
        return Err("A trip needs 1 to 12 places, each with its store's name.".into());
    }
    if !within(&t.start) || !t.places.iter().all(|p| within(&p.point)) {
        return Err("A point is a latitude and then a longitude, such as [40.7128, -74.0060].".into());
    }
    store::write_json(&dir.join(FILE), t)
}

pub fn off(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("The trip could not be removed: {e}")),
        _ => Ok(()),
    }
}

fn straight(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    let (la, lb) = (a[0].to_radians(), b[0].to_radians());
    let (dy, dx) = ((lb - la) / 2.0, (b[1] - a[1]).to_radians() / 2.0);
    2.0 * 3958.8 * (dy.sin().powi(2) + la.cos() * lb.cos() * dx.sin().powi(2)).sqrt().min(1.0).asin()
}

/// The first 5 miles at 20 mph, for town and lights, and the rest at 50.
fn minutes(miles: f64) -> f64 {
    miles.min(5.0) * 3.0 + (miles - 5.0).max(0.0) * 1.2
}

pub fn view(t: &Trip) -> View {
    let points: Vec<&[f64; 2]> = std::iter::once(&t.start).chain(t.places.iter().map(|p| &p.point)).collect();
    let round = |x: f64| (x * 100.0).round() / 100.0;
    let miles: Vec<Vec<f64>> = points
        .iter()
        .map(|a| points.iter().map(|b| round(straight(a, b) * WINDING)).collect())
        .collect();
    View {
        car: t.car.clone(),
        mpg: t.mpg,
        gas: t.gas,
        gas_on: t.gas_on,
        gas_from: t.gas_from.clone(),
        places: t
            .places
            .iter()
            .map(|p| Stop {
                store: p.store.clone(),
                at: p.at.clone(),
            })
            .collect(),
        minutes: miles.iter().map(|r| r.iter().map(|m| round(minutes(*m))).collect()).collect(),
        miles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_go_both_ways_and_the_start_stays_here() {
        let day: NaiveDate = "2027-01-05".parse().unwrap();
        let good = Trip {
            car: "Small car".into(),
            mpg: 30.0,
            gas: 4.0,
            gas_on: day,
            gas_from: String::new(),
            start: [40.0, -75.0],
            places: vec![Place {
                store: "Big Box".into(),
                at: "1 Main St".into(),
                point: [40.1, -75.0],
            }],
        };
        let v = view(&good);
        // A tenth of a degree of latitude is 6.91 miles, so 8.98 on the road.
        assert_eq!(v.miles, [[0.0, 8.98], [8.98, 0.0]]);
        assert_eq!(v.minutes[0][1], 19.78);
        let sent = serde_json::to_string(&v).unwrap();
        assert!(!sent.contains("-75") && !sent.contains("start"), "{sent}");

        let dir = std::env::temp_dir().join(format!("budget-peek-trip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        save(&dir, &good, day).unwrap();
        for bad in [
            Trip { mpg: 0.0, ..good.clone() },
            Trip {
                gas: 499.0,
                ..good.clone()
            },
            Trip {
                gas_on: day.succ_opt().unwrap(),
                ..good.clone()
            },
            Trip {
                start: [-120.0, 40.0],
                ..good.clone()
            },
            Trip {
                places: vec![],
                ..good.clone()
            },
        ] {
            assert!(save(&dir, &bad, day).is_err());
        }
        assert_eq!(load(&dir).unwrap(), Some(good));
        off(&dir).unwrap();
        off(&dir).unwrap();
        assert_eq!(load(&dir).unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
