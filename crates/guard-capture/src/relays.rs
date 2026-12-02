// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! The relays of bitchat's location channels.
//!
//! bitchat sends the messages of a geohash to the 5 relays closest to the geohash's
//! centre, from its list `relays/online_relays_gps.csv` (ties broken by host, so that
//! every device picks the same relays). This module does the same.

use anyhow::{bail, Context, Result};

/// The list bitchat reads.
pub const LIST_URL: &str =
    "https://raw.githubusercontent.com/permissionlesstech/bitchat/refs/heads/main/relays/online_relays_gps.csv";

/// The relays bitchat uses when no location is involved.
pub const DEFAULT: [&str; 4] = [
    "relay.damus.io",
    "nos.lol",
    "relay.primal.net",
    "offchain.pub",
];

/// How many relays bitchat uses for one geohash.
pub const PER_GEOHASH: usize = 5;

/// A relay and its position.
#[derive(Clone, Debug, PartialEq)]
pub struct Relay {
    pub host: String,
    pub lat: f64,
    pub lon: f64,
}

impl Relay {
    pub fn url(&self) -> String {
        format!("wss://{}", self.host)
    }
}

/// Reads the list (`Relay URL,Latitude,Longitude`).
pub fn parse(csv: &str) -> Result<Vec<Relay>> {
    let mut lines = csv.lines().map(str::trim).filter(|l| !l.is_empty());
    let header = lines
        .next()
        .context("empty relay list")?
        .to_ascii_lowercase();
    if header.replace(' ', "") != "relayurl,latitude,longitude"
        && header.replace(' ', "") != "relayurl,lat,lon"
    {
        bail!("relay list: unknown header");
    }
    let mut relays: Vec<Relay> = Vec::new();
    for line in lines {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        let [host, lat, lon] = parts[..] else {
            bail!("relay list: bad line {line:?}");
        };
        let host = host
            .trim_start_matches("wss://")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        let lat: f64 = lat.parse().with_context(|| format!("latitude {lat:?}"))?;
        let lon: f64 = lon.parse().with_context(|| format!("longitude {lon:?}"))?;
        if host.is_empty() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            bail!("relay list: bad line {line:?}");
        }
        if !relays.iter().any(|r| r.host == host) {
            relays.push(Relay { host, lat, lon });
        }
    }
    Ok(relays)
}

/// Reads the list from a file, or from bitchat's repository.
pub fn load(file: Option<&std::path::Path>) -> Result<Vec<Relay>> {
    let text = match file {
        Some(f) => std::fs::read_to_string(f).with_context(|| f.display().to_string())?,
        None => ureq::get(LIST_URL)
            .call()
            .context("relay list")?
            .body_mut()
            .read_to_string()
            .context("relay list")?,
    };
    parse(&text)
}

const BASE32: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// True for a geohash bitchat accepts (1 to 12 characters of its alphabet).
pub fn is_geohash(g: &str) -> bool {
    (1..=12).contains(&g.len()) && g.bytes().all(|b| BASE32.contains(&b.to_ascii_lowercase()))
}

/// The centre of a geohash (latitude, longitude).
pub fn centre(geohash: &str) -> Option<(f64, f64)> {
    if !is_geohash(geohash) {
        return None;
    }
    let (mut lat, mut lon) = ((-90.0f64, 90.0f64), (-180.0f64, 180.0f64));
    let mut even = true;
    for b in geohash.bytes() {
        let v = BASE32.iter().position(|c| *c == b.to_ascii_lowercase())?;
        for bit in (0..5).rev() {
            let on = (v >> bit) & 1 == 1;
            let range = if even { &mut lon } else { &mut lat };
            let mid = (range.0 + range.1) / 2.0;
            if on {
                range.0 = mid;
            } else {
                range.1 = mid;
            }
            even = !even;
        }
    }
    Some(((lat.0 + lat.1) / 2.0, (lon.0 + lon.1) / 2.0))
}

/// The `count` relays closest to a point, ties broken by host (as bitchat does).
pub fn closest(relays: &[Relay], lat: f64, lon: f64, count: usize) -> Vec<Relay> {
    let unit = |lat: f64, lon: f64| {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin())
    };
    let q = unit(lat, lon);
    let mut scored: Vec<(f64, &Relay)> = relays
        .iter()
        .map(|r| {
            let u = unit(r.lat, r.lon);
            (1.0 - (q.0 * u.0 + q.1 * u.1 + q.2 * u.2), r)
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.host.cmp(&b.1.host)));
    scored
        .into_iter()
        .take(count)
        .map(|(_, r)| r.clone())
        .collect()
}

/// The relays of a geohash's channel.
pub fn of_geohash(relays: &[Relay], geohash: &str) -> Vec<Relay> {
    match centre(geohash) {
        Some((lat, lon)) => closest(relays, lat, lon, PER_GEOHASH),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "Relay URL,Latitude,Longitude\n\
        relay.paris.example,48.85,2.35\n\
        wss://Relay.Lyon.example/,45.76,4.83\n\
        b.tokyo.example,35.68,139.69\n\
        a.tokyo.example,35.68,139.69\n\
        relay.paris.example,48.85,2.35\n";

    #[test]
    fn reads_bitchat_list() {
        let r = parse(LIST).unwrap();
        assert_eq!(r.len(), 4);
        assert_eq!(r[1].host, "relay.lyon.example");
        assert_eq!(r[1].url(), "wss://relay.lyon.example");
        assert!(parse("Host,Lat\nx,1").is_err());
        assert!(parse("Relay URL,Latitude,Longitude\nx,100,1").is_err());
    }

    #[test]
    fn centre_of_a_geohash() {
        // "u09tvw" is in Paris.
        let (lat, lon) = centre("u09tvw").unwrap();
        assert!(
            (lat - 48.86).abs() < 0.01 && (lon - 2.35).abs() < 0.02,
            "{lat} {lon}"
        );
        let (lat, lon) = centre("s").unwrap();
        assert_eq!((lat, lon), (22.5, 22.5));
        assert_eq!(centre("ua"), None, "a is not in the alphabet");
        assert_eq!(centre(""), None);
    }

    #[test]
    fn closest_relays_like_bitchat() {
        let r = parse(LIST).unwrap();
        let near: Vec<String> = of_geohash(&r, "u09").into_iter().map(|r| r.host).collect();
        assert_eq!(
            near,
            [
                "relay.paris.example",
                "relay.lyon.example",
                "a.tokyo.example",
                "b.tokyo.example"
            ]
        );
        let tokyo = closest(&r, 35.0, 139.0, 1);
        assert_eq!(tokyo[0].host, "a.tokyo.example", "ties: by host");
    }
}
