//! Test de performance de 60 s, sans jeu: réactivité (précision des réveils de threads),
//! puissance processeur (tous les cœurs) et fluidité d'affichage (images d'une scène animée).
//! Sert à comparer avant / après optimisation.
use crate::data_dir;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

pub const LATENCY_S: u64 = 10;
pub const CPU_S: u64 = 20;
pub const RENDER_S: u64 = 30;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct BenchResult {
    pub date: String,
    /// Retard moyen et 99e centile d'un réveil demandé à 1 ms (µs): plus bas = plus réactif.
    pub latency_avg_us: f64,
    pub latency_p99_us: f64,
    /// Millions d'opérations par seconde, tous cœurs.
    pub cpu_score: f64,
    pub fps_avg: f64,
    pub fps_low1: f64,
}

/// Retard des réveils: on demande 1 ms de pause, on mesure le dépassement.
pub fn latency(dur: Duration) -> (f64, f64) {
    let end = Instant::now() + dur;
    let mut late = vec![];
    while Instant::now() < end {
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(1));
        late.push((t.elapsed().as_secs_f64() * 1e6 - 1000.0).max(0.0));
    }
    (late.iter().sum::<f64>() / late.len().max(1) as f64, percentile(&mut late, 0.99))
}

/// Calcul entier sur tous les cœurs pendant `dur`; renvoie des millions d'itérations par seconde.
pub fn cpu(dur: Duration) -> f64 {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let (stop, total) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
    let threads: Vec<_> = (0..n)
        .map(|i| {
            let (stop, total) = (stop.clone(), total.clone());
            std::thread::spawn(move || {
                let (mut x, mut count) = (0x9E37_79B9_7F4A_7C15u64 ^ i as u64, 0u64);
                while !stop.load(Ordering::Relaxed) {
                    for _ in 0..10_000 {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                    }
                    count += 10_000;
                }
                std::hint::black_box(x);
                total.fetch_add(count, Ordering::Relaxed);
            })
        })
        .collect();
    std::thread::sleep(dur);
    stop.store(true, Ordering::Relaxed);
    threads.into_iter().for_each(|t| drop(t.join()));
    total.load(Ordering::Relaxed) as f64 / dur.as_secs_f64() / 1e6
}

fn percentile(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// FPS moyens et 1 % low à partir des temps d'image (s).
pub fn frames(dts: &[f32]) -> (f64, f64) {
    let total: f64 = dts.iter().map(|d| *d as f64).sum();
    if total <= 0.0 {
        return (0.0, 0.0);
    }
    let mut worst: Vec<f64> = dts.iter().map(|d| *d as f64).collect();
    worst.sort_by(|a, b| b.total_cmp(a));
    let w = &worst[..worst.len().div_ceil(100)];
    (dts.len() as f64 / total, w.len() as f64 / w.iter().sum::<f64>())
}

fn path() -> PathBuf {
    data_dir().join("tests.json")
}

pub fn history() -> Vec<BenchResult> {
    fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(r: &BenchResult) -> std::io::Result<()> {
    let mut h = history();
    h.push(r.clone());
    fs::create_dir_all(data_dir())?;
    fs::write(path(), serde_json::to_string_pretty(&h)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_stats_and_probes() {
        let mut dts = vec![0.01f32; 198];
        dts.extend([0.05, 0.05]);
        let (avg, low) = frames(&dts);
        assert!((avg - 200.0 / 2.08).abs() < 0.01, "{avg}");
        assert!((low - 20.0).abs() < 0.01, "{low}");
        assert_eq!(frames(&[]), (0.0, 0.0));
        let (a, p) = latency(Duration::from_millis(50));
        assert!(a >= 0.0 && p >= a * 0.5);
        assert!(cpu(Duration::from_millis(100)) > 1.0);
    }
}
