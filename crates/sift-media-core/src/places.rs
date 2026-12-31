use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

const CITIES_GZ: &[u8] = include_bytes!("../data/cities.tsv.gz");
const EARTH_RADIUS_KM: f64 = 6371.0088;

#[derive(Debug)]
pub struct Cities {
    lat: Vec<f64>,
    lon: Vec<f64>,
    names: Vec<String>,
    countries: Vec<String>,
    cells: HashMap<i32, Vec<u32>>,
}

fn row(lat: f64) -> i32 {
    (lat.floor() as i32 + 90).clamp(0, 180)
}

fn col(lon: f64) -> i32 {
    (lon.floor() as i32 + 180).rem_euclid(360)
}

fn cell(r: i32, c: i32) -> i32 {
    r * 360 + c
}

fn km_between(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().min(1.0).asin()
}

impl Cities {
    fn parse() -> anyhow::Result<Self> {
        let mut gz = flate2::read::GzDecoder::new(CITIES_GZ);
        let mut text = String::new();
        gz.read_to_string(&mut text)?;
        let mut lat = Vec::new();
        let mut lon = Vec::new();
        let mut names = Vec::new();
        let mut countries = Vec::new();
        let mut cells: HashMap<i32, Vec<u32>> = HashMap::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 4 {
                continue;
            }
            let (Ok(la), Ok(lo)) = (parts[2].parse::<f64>(), parts[3].parse::<f64>()) else {
                continue;
            };
            let idx = lat.len() as u32;
            lat.push(la);
            lon.push(lo);
            names.push(parts[1].to_string());
            countries.push(parts[0].to_string());
            cells.entry(cell(row(la), col(lo))).or_default().push(idx);
        }
        anyhow::ensure!(!lat.is_empty(), "embedded GeoNames list is empty");
        Ok(Self {
            lat,
            lon,
            names,
            countries,
            cells,
        })
    }

    fn nearest(&self, latitude: f64, longitude: f64) -> Option<usize> {
        let r0 = row(latitude);
        let c0 = col(longitude);
        let mut best: Option<(usize, f64)> = None;
        for ring in 0..=361i32 {
            if let Some((_, best_d)) = best {
                if ((ring - 1) as f64).powi(2) > best_d {
                    break;
                }
            }
            for r in (r0 - ring)..=(r0 + ring) {
                if !(0..=180).contains(&r) {
                    continue;
                }
                let edge = r == r0 - ring || r == r0 + ring;
                let mut c = c0 - ring;
                while c <= c0 + ring {
                    if !edge && ring > 0 && c != c0 - ring && c != c0 + ring {
                        c += 1;
                        continue;
                    }
                    let wrapped = c.rem_euclid(360);
                    if let Some(list) = self.cells.get(&cell(r, wrapped)) {
                        for &i in list {
                            let i = i as usize;
                            let dy = self.lat[i] - latitude;
                            let mut dx = (self.lon[i] - longitude).abs();
                            if dx > 180.0 {
                                dx = 360.0 - dx;
                            }
                            let d = dy * dy + dx * dx;
                            if best.is_none_or(|(_, bd)| d < bd) {
                                best = Some((i, d));
                            }
                        }
                    }
                    c += 1;
                }
            }
        }
        best.map(|(i, _)| i)
    }

    pub fn place_of(&self, latitude: f64, longitude: f64) -> Option<(String, String)> {
        let i = self.nearest(latitude, longitude)?;
        let country = self.countries[i].trim();
        if country.is_empty() {
            return None;
        }
        if km_between(latitude, longitude, self.lat[i], self.lon[i]) > 200.0 {
            return None;
        }
        Some((country.to_string(), self.names[i].trim().to_string()))
    }
}

pub fn cities() -> anyhow::Result<&'static Cities> {
    static CITIES: OnceLock<Result<Cities, String>> = OnceLock::new();
    match CITIES.get_or_init(|| Cities::parse().map_err(|e| e.to_string())) {
        Ok(c) => Ok(c),
        Err(e) => anyhow::bail!("embedded GeoNames data failed to load: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_list_and_finds_known_city() {
        let c = cities().unwrap();
        let (country, city) = c.place_of(12.9716, 77.5946).unwrap();
        assert_eq!(country, "India");
        assert!(!city.is_empty());
        assert!(c.place_of(0.0, 0.0).is_none());
    }
}
