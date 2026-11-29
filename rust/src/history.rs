//! Battery history: a small CSV in %APPDATA%\BudsControl, appended only when a level changes,
//! and turned into chart paths for the window.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::protocol::Battery;

const MAX_BYTES: u64 = 512 * 1024;

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("BudsControl")
}

fn file() -> PathBuf {
    dir().join("battery.csv")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub t: u64,
    pub levels: [Option<u8>; 3], // left, right, case
}

/// Remembers the last written levels so unchanged readings are not written again.
#[derive(Default)]
pub struct Recorder {
    last: Option<[Option<u8>; 3]>,
}

impl Recorder {
    pub fn record(&mut self, battery: &[Option<Battery>; 3]) {
        let levels = battery.map(|b| b.map(|b| b.level));
        if levels.iter().all(Option::is_none) || self.last == Some(levels) {
            return;
        }
        self.last = Some(levels);
        let _ = fs::create_dir_all(dir());
        let path = file();
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            trim(&path);
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
            let cell = |l: Option<u8>| l.map_or("-1".to_string(), |v| v.to_string());
            let _ = writeln!(f, "{},{},{},{}", now(), cell(levels[0]), cell(levels[1]), cell(levels[2]));
        }
    }
}

/// Keep the newer half of an oversized log.
fn trim(path: &PathBuf) {
    if let Ok(text) = fs::read_to_string(path) {
        let lines: Vec<&str> = text.lines().collect();
        let keep = lines[lines.len() / 2..].join("\n") + "\n";
        let _ = fs::write(path, keep);
    }
}

pub fn load(since_secs: u64) -> Vec<Sample> {
    let cutoff = now().saturating_sub(since_secs);
    let Ok(f) = fs::File::open(file()) else { return Vec::new() };
    BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| {
            let v: Vec<i64> = line.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 4 || (v[0] as u64) < cutoff {
                return None;
            }
            let lvl = |x: i64| (1..=100).contains(&x).then_some(x as u8); // 0 = not reporting
            Some(Sample { t: v[0] as u64, levels: [lvl(v[1]), lvl(v[2]), lvl(v[3])] })
        })
        .collect()
}

/// SVG-style path commands for one battery over the last `span` seconds, in a 1000 x 100
/// viewbox (x = time, y = 100 - level). Each level holds until the next reading (step chart).
pub fn path(samples: &[Sample], index: usize, span: u64) -> String {
    let end = now();
    let start = end.saturating_sub(span);
    let x = |t: u64| (t.saturating_sub(start) as f64 / span.max(1) as f64 * 1000.0).clamp(0.0, 1000.0);
    let mut out = String::new();
    let mut prev: Option<(f64, u8)> = None;
    for s in samples {
        let Some(level) = s.levels[index] else {
            prev = None; // gap while unknown (for example, disconnected)
            continue;
        };
        let (px, py) = (x(s.t), 100.0 - level as f64);
        match prev {
            None => out.push_str(&format!("M {px:.1} {py:.1} ")),
            Some((_, _)) => out.push_str(&format!("H {px:.1} V {py:.1} ")),
        }
        prev = Some((px, level));
    }
    if prev.is_some() {
        out.push_str("H 1000 ");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_path_and_gaps() {
        let t = now();
        let s = |dt: u64, l: Option<u8>| Sample { t: t - dt, levels: [l, None, None] };
        let samples = [s(3600, Some(90)), s(1800, Some(80)), s(900, None), s(600, Some(70))];
        let p = path(&samples, 0, 3600);
        assert!(p.starts_with("M 0.0 10.0 H 500.0 V 20.0 M "), "{p}");
        assert!(p.ends_with("H 1000 "), "{p}");
        assert_eq!(path(&samples, 1, 3600), "");
    }
}
