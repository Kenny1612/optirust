//! Disque: analyse de l'espace (dossiers et fichiers les plus gros), fichiers en double,
//! santé des disques (SMART via Windows).
use std::{
    collections::HashMap,
    fs,
    hash::Hasher,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub size: u64,
}

// ---------- Disques ----------

#[derive(Clone, Debug)]
pub struct Drive {
    /// « C:\ »
    pub root: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub fs: String,
}

/// Disques locaux fixes (pas les lecteurs réseau ni USB amovibles).
pub fn drives() -> Vec<Drive> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::*;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
        // SAFETY: appels Win32 en lecture seule, chaînes terminées par 0, tampons de la taille annoncée.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let root = format!("{}:\\", (b'A' + i) as char);
                let w = wide(&root);
                if unsafe { GetDriveTypeW(w.as_ptr()) } != 3 {
                    return None; // 3 = DRIVE_FIXED
                }
                let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
                if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } == 0 {
                    return None;
                }
                let (mut name, mut fs) = ([0u16; 261], [0u16; 64]);
                let ok = unsafe {
                    GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), 261, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), fs.as_mut_ptr(), 64)
                } != 0;
                let label = if ok && name[0] != 0 { text(&name) } else { "Disque local".into() };
                Some(Drive { root, label, total, free, fs: if ok { text(&fs) } else { String::new() } })
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        vec![
            Drive { root: home, label: "Disque local".into(), total: 953 << 30, free: 95 << 30, fs: "NTFS".into() },
            Drive { root: "/tmp".into(), label: "HDD".into(), total: 465 << 30, free: 388 << 30, fs: "NTFS".into() },
        ]
    }
}

// ---------- Analyse ----------

/// Types de fichiers, comme les onglets d'un analyseur de disque.
pub const KINDS: [&str; 6] = ["Vidéos", "Musique", "Images", "Documents", "Archives", "Autres"];

pub fn kind(ext: &str) -> usize {
    match ext {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" | "mpg" | "mpeg" | "ts" => 0,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => 1,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tif" | "tiff" | "raw" | "cr2" | "nef" | "psd" | "svg" | "ico" => 2,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "txt" | "rtf" | "csv" | "md" | "epub" => 3,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab" | "zst" => 4,
        _ => 5,
    }
}

/// Dossier analysé: taille, nombre de fichiers et sous-dossiers (récursifs).
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub dirs: u64,
    pub parent: usize,
    pub children: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct KindStats {
    pub count: u64,
    pub size: u64,
    /// Les plus gros fichiers de ce type.
    pub top: Vec<Entry>,
}

/// Résultat d'une analyse: arbre des dossiers (navigation instantanée), extensions, types.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub root: PathBuf,
    /// nodes[0] = racine.
    pub nodes: Vec<Node>,
    /// (extension, nombre, taille), du plus gros au plus petit.
    pub exts: Vec<(String, u64, u64)>,
    pub kinds: Vec<KindStats>,
    pub stopped: bool,
}

impl Scan {
    pub fn path(&self, mut i: usize) -> PathBuf {
        let mut parts = vec![];
        while i != 0 {
            parts.push(self.nodes[i].name.as_str());
            i = self.nodes[i].parent;
        }
        let mut p = self.root.clone();
        p.extend(parts.iter().rev());
        p
    }
}

/// Avancement lisible pendant l'analyse, et demande d'arrêt.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
}

const TOP: usize = 200;

fn keep_top(top: &mut Vec<Entry>, path: impl FnOnce() -> PathBuf, size: u64) {
    if top.len() < TOP || size > top.last().map_or(0, |e| e.size) {
        let i = top.partition_point(|e| e.size >= size);
        top.insert(i, Entry { path: path(), size });
        top.truncate(TOP);
    }
}

pub fn scan(root: &Path, p: &Progress) -> Scan {
    let mut s = Scan { root: root.to_path_buf(), nodes: vec![Node { name: root.display().to_string(), ..Default::default() }], kinds: vec![KindStats::default(); KINDS.len()], ..Default::default() };
    let mut exts: HashMap<String, (u64, u64)> = HashMap::new();
    // shortcut: un seul fil de lecture; paralléliser par sous-dossier si l'analyse d'un gros disque est trop lente.
    visit(&mut s, &mut exts, root, 0, p);
    s.stopped = p.stop.load(Ordering::Relaxed);
    s.exts = exts.into_iter().map(|(e, (n, b))| (e, n, b)).collect();
    s.exts.sort_by_key(|x| std::cmp::Reverse(x.2));
    s
}

fn visit(s: &mut Scan, exts: &mut HashMap<String, (u64, u64)>, dir: &Path, idx: usize, p: &Progress) {
    if p.stop.load(Ordering::Relaxed) {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue; // liens et jonctions: pas de double comptage ni de boucle
        }
        if ft.is_dir() {
            let child = s.nodes.len();
            s.nodes.push(Node { name: e.file_name().to_string_lossy().into_owned(), parent: idx, ..Default::default() });
            s.nodes[idx].children.push(child);
            visit(s, exts, &e.path(), child, p);
            let (size, files, dirs) = (s.nodes[child].size, s.nodes[child].files, s.nodes[child].dirs);
            let n = &mut s.nodes[idx];
            (n.size, n.files, n.dirs) = (n.size + size, n.files + files, n.dirs + dirs + 1);
        } else {
            let size = e.metadata().map_or(0, |m| m.len());
            let name = e.file_name();
            let ext = Path::new(&name).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let k = &mut s.kinds[kind(&ext)];
            (k.count, k.size) = (k.count + 1, k.size + size);
            keep_top(&mut k.top, || e.path(), size);
            let x = exts.entry(ext).or_default();
            (x.0, x.1) = (x.0 + 1, x.1 + size);
            let n = &mut s.nodes[idx];
            (n.size, n.files) = (n.size + size, n.files + 1);
            p.files.fetch_add(1, Ordering::Relaxed);
            p.bytes.fetch_add(size, Ordering::Relaxed);
        }
    }
}

/// Fichiers directs d'un dossier (la vue Dossiers et fichiers les liste avec les sous-dossiers).
pub fn files_in(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| Entry { path: e.path(), size: e.metadata().map_or(0, |m| m.len()) })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|e| std::cmp::Reverse(e.size));
    v
}

/// Fichiers sous `dir`, sans suivre les liens ni jonctions (pas de double comptage ni de boucle).
fn walk(dir: &Path, stop: &AtomicBool, f: &mut dyn FnMut(PathBuf, u64)) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                f(e.path(), m.len());
            }
        }
    }
}

fn content_hash(path: &Path) -> Option<u64> {
    let mut f = fs::File::open(path).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(h.finish());
        }
        h.write(&buf[..n]);
    }
}

/// Groupes de fichiers identiques (au moins `min_size` octets), du groupe qui gaspille le plus
/// au moins. Comparaison par taille puis par contenu complet.
// shortcut: empreinte 64 bits (SipHash), collision très improbable mais possible; comparer octet par octet si on supprime sans confirmation un jour.
pub fn duplicates(roots: &[PathBuf], min_size: u64, stop: &AtomicBool) -> Vec<(u64, Vec<PathBuf>)> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for r in roots {
        walk(r, stop, &mut |p, s| {
            if s >= min_size {
                by_size.entry(s).or_default().push(p);
            }
        });
    }
    let mut groups = vec![];
    for (size, paths) in by_size.into_iter().filter(|(_, v)| v.len() > 1) {
        let mut by_hash: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        for p in paths {
            if stop.load(Ordering::Relaxed) {
                return groups;
            }
            if let Some(h) = content_hash(&p) {
                by_hash.entry(h).or_default().push(p);
            }
        }
        groups.extend(by_hash.into_values().filter(|v| v.len() > 1).map(|mut v| {
            v.sort();
            (size, v)
        }));
    }
    groups.sort_by_key(|(s, v)| std::cmp::Reverse(s * (v.len() as u64 - 1)));
    groups
}

#[derive(Clone, Debug)]
pub struct Health {
    pub name: String,
    pub media: String,
    pub status: String,
    pub size_gb: u64,
    pub temp: Option<u64>,
    pub wear: Option<u64>,
    pub hours: Option<u64>,
}

/// État des disques physiques (santé Windows + compteurs de fiabilité SMART quand exposés).
pub fn health() -> Vec<Health> {
    if !cfg!(windows) {
        return vec![Health { name: "Samsung SSD 980 1TB".into(), media: "SSD".into(), status: "Healthy".into(), size_gb: 932, temp: Some(41), wear: Some(3), hours: Some(5120) }];
    }
    let script = "Get-PhysicalDisk | ForEach-Object { $r = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue; \
        [pscustomobject]@{ name=$_.FriendlyName; media=[string]$_.MediaType; status=[string]$_.HealthStatus; size=[math]::Round($_.Size/1GB); \
        temp=$r.Temperature; wear=$r.Wear; hours=$r.PowerOnHours } } | ConvertTo-Json -Compress";
    crate::powershell_json(script, &[])
        .unwrap_or_default()
        .iter()
        .map(|v| Health {
            name: v["name"].as_str().unwrap_or("Disque").trim().to_string(),
            media: v["media"].as_str().unwrap_or_default().to_string(),
            status: v["status"].as_str().unwrap_or_default().to_string(),
            size_gb: v["size"].as_u64().unwrap_or(0),
            temp: v["temp"].as_u64().filter(|t| *t > 0),
            wear: v["wear"].as_u64(),
            hours: v["hours"].as_u64(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_and_duplicates() {
        let root = std::env::temp_dir().join("optirust-disk-test");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/big.bin"), vec![7u8; 5000]).unwrap();
        fs::write(root.join("a/copy.bin"), vec![7u8; 5000]).unwrap();
        fs::write(root.join("other.bin"), vec![8u8; 5000]).unwrap();
        fs::write(root.join("small.txt"), "x").unwrap();
        let stop = AtomicBool::new(false);
        let s = scan(&root, &Progress::default());
        let r = &s.nodes[0];
        assert_eq!((r.size, r.files, r.dirs), (15001, 4, 2));
        let a = r.children[0];
        assert_eq!((s.nodes[a].size, s.nodes[a].files, s.nodes[a].dirs), (10000, 2, 1));
        assert_eq!(s.path(s.nodes[a].children[0]), root.join("a").join("b"));
        assert_eq!(s.kinds[5].count, 3);
        assert_eq!(s.exts[0], ("bin".to_string(), 3, 15000));
        assert_eq!(files_in(&root).len(), 2);
        let d = duplicates(std::slice::from_ref(&root), 1000, &stop);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].1.len(), 2);
    }
}
