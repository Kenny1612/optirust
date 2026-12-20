//! Enregistrement de sessions de jeu (CSV) et résumé: FPS moyens, 1 % low, saccades.
//! Sert aussi au comparatif avant / après optimisation.
use crate::{data_dir, perf::Sample};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

pub fn dir() -> PathBuf {
    data_dir().join("sessions")
}

const HEADER: &str = "t_s,fps,frametime_ms,low1,cpu,gpu,gpu_temp,cpu_temp,ram_gb,ping_ms,frames_ms";

pub struct Recorder {
    file: BufWriter<File>,
    pub path: PathBuf,
    start: std::time::Instant,
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|v| format!("{v:.1}")).unwrap_or_default()
}

impl Recorder {
    /// Nouveau fichier `sessions/<jeu>_<date>.csv`.
    pub fn start(app: &str) -> io::Result<Self> {
        fs::create_dir_all(dir())?;
        let game: String = app.trim_end_matches(".exe").chars().filter(|c| c.is_alphanumeric() || *c == '-').collect();
        let game = if game.is_empty() { "bureau".into() } else { game };
        let date = crate::now_utc().replace([':', ' '], "-");
        let path = dir().join(format!("{game}_{date}.csv"));
        let mut file = BufWriter::new(File::create(&path)?);
        writeln!(file, "{HEADER}")?;
        Ok(Recorder { file, path, start: std::time::Instant::now() })
    }

    pub fn write(&mut self, s: &Sample) -> io::Result<()> {
        let frames: Vec<String> = s.new_frames.iter().map(|f| format!("{f:.2}")).collect();
        writeln!(
            self.file,
            "{:.1},{},{},{},{:.0},{},{},{},{:.1},{},{}",
            self.start.elapsed().as_secs_f32(),
            opt(s.fps),
            opt(s.frametime_ms),
            opt(s.low1),
            s.cpu,
            opt(s.gpu),
            opt(s.gpu_temp),
            opt(s.cpu_temp),
            s.ram_used_gb,
            opt(s.ping_ms),
            frames.join(";")
        )
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.file.flush();
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub path: PathBuf,
    pub game: String,
    pub date: String,
    pub duration_s: f32,
    pub frames: usize,
    pub avg_fps: f32,
    pub low1: f32,
    /// Images plus de 2,5 fois plus longues que la médiane.
    pub stutters: usize,
    pub avg_cpu: f32,
    pub avg_gpu: Option<f32>,
    pub max_gpu_temp: Option<f32>,
    pub max_cpu_temp: Option<f32>,
    pub avg_ping: Option<f32>,
    /// Répartition des temps d'image par cases de 1 ms (0 à 39 ms, la dernière regroupe le reste).
    pub hist: Vec<u32>,
}

fn avg(v: &[f32]) -> Option<f32> {
    (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32)
}

/// Résumé d'un fichier de session.
pub fn summarize(path: &Path) -> Option<Summary> {
    let text = fs::read_to_string(path).ok()?;
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let (game, date) = stem.split_once('_').unwrap_or((&stem, ""));
    let mut s = Summary { path: path.into(), game: game.into(), date: date.into(), ..Default::default() };
    let (mut frames, mut cpu, mut gpu, mut gt, mut ct, mut ping) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    for line in text.lines().skip(1) {
        let c: Vec<&str> = line.split(',').collect();
        if c.len() < 11 {
            continue;
        }
        let f = |i: usize| c[i].parse::<f32>().ok();
        s.duration_s = f(0).unwrap_or(s.duration_s);
        cpu.extend(f(4));
        gpu.extend(f(5));
        gt.extend(f(6));
        ct.extend(f(7));
        ping.extend(f(9));
        frames.extend(c[10].split(';').filter_map(|x| x.parse::<f32>().ok()).filter(|x| *x > 0.0));
    }
    s.frames = frames.len();
    s.hist = vec![0; 40];
    for f in &frames {
        s.hist[(*f as usize).min(39)] += 1;
    }
    let total: f32 = frames.iter().sum();
    if total > 0.0 {
        s.avg_fps = frames.len() as f32 * 1000.0 / total;
        let mut sorted = frames.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let worst = &sorted[..sorted.len().div_ceil(100)];
        s.low1 = 1000.0 / avg(worst).unwrap_or(1.0);
        let median = sorted[sorted.len() / 2];
        s.stutters = frames.iter().filter(|f| **f > median * 2.5).count();
    }
    s.avg_cpu = avg(&cpu).unwrap_or(0.0);
    s.avg_gpu = avg(&gpu);
    s.max_gpu_temp = gt.into_iter().reduce(f32::max);
    s.max_cpu_temp = ct.into_iter().reduce(f32::max);
    s.avg_ping = avg(&ping);
    Some(s)
}

/// Toutes les sessions, la plus récente en premier.
pub fn list() -> Vec<Summary> {
    let mut v: Vec<Summary> = fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "csv"))
        .filter_map(|p| summarize(&p))
        .collect();
    v.sort_by(|a, b| b.date.cmp(&a.date));
    v
}

/// Enregistre une image RGBA (non prémultipliée, 4 octets par pixel) en PNG.
pub fn save_png(path: &Path, rgba: &[u8], w: u32, h: u32) -> io::Result<()> {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(io::Error::other)?;
    wr.write_image_data(rgba).map_err(io::Error::other)?;
    wr.finish().map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_then_summarize() {
        let path = std::env::temp_dir().join(format!("optirust-test-{}", std::process::id())).join("cs2_2026-01-01-12-00-00.csv");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut r = Recorder { file: BufWriter::new(File::create(&path).unwrap()), path: path.clone(), start: std::time::Instant::now() };
        writeln!(r.file, "{HEADER}").unwrap();
        // 200 images à 10 ms, dont 2 à 50 ms.
        let mut frames = vec![10.0; 198];
        frames.extend([50.0, 50.0]);
        let s = Sample { fps: Some(100.0), cpu: 40.0, gpu: Some(90.0), gpu_temp: Some(70.0), new_frames: frames, ..Default::default() };
        r.write(&s).unwrap();
        drop(r);
        let sum = summarize(&path).unwrap();
        assert_eq!((sum.game.as_str(), sum.frames, sum.stutters), ("cs2", 200, 2));
        assert!((sum.avg_fps - 200.0 * 1000.0 / 2080.0).abs() < 0.1, "{}", sum.avg_fps);
        assert!((sum.low1 - 20.0).abs() < 0.1, "1 % low = pires 2 images: {}", sum.low1);
        assert_eq!(sum.max_gpu_temp, Some(70.0));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn png_round_trip() {
        let path = std::env::temp_dir().join(format!("optirust-png-{}.png", std::process::id()));
        let px = [255, 0, 0, 255, 0, 102, 204, 128];
        save_png(&path, &px, 2, 1).unwrap();
        let mut rd = png::Decoder::new(io::BufReader::new(File::open(&path).unwrap())).read_info().unwrap();
        let mut buf = vec![0; rd.output_buffer_size().unwrap()];
        let info = rd.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(&buf[..8], &px);
        let _ = fs::remove_file(path);
    }
}
