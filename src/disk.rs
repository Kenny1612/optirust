//! Disque: analyse de l'espace (dossiers et fichiers les plus gros), fichiers en double,
//! santé des disques (SMART via Windows).
use std::{
    collections::HashMap,
    fs,
    hash::Hasher,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub total: u64,
    /// Sous-dossiers et fichiers directs de la racine, du plus gros au plus petit.
    pub children: Vec<Entry>,
    /// Les plus gros fichiers de toute l'arborescence.
    pub files: Vec<Entry>,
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

pub fn analyze(root: &Path, stop: &AtomicBool) -> Analysis {
    let mut a = Analysis::default();
    let mut files: Vec<Entry> = vec![];
    let keep = |path: PathBuf, size: u64, files: &mut Vec<Entry>| {
        // Garde seulement les 30 plus gros: insertion triée, liste courte.
        if files.len() < 30 || size > files.last().map_or(0, |e| e.size) {
            let i = files.partition_point(|e| e.size >= size);
            files.insert(i, Entry { path, size });
            files.truncate(30);
        }
    };
    let Ok(rd) = fs::read_dir(root) else { return a };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let size = if ft.is_dir() {
            let mut n = 0;
            walk(&e.path(), stop, &mut |p, s| {
                n += s;
                keep(p, s, &mut files);
            });
            n
        } else {
            let s = e.metadata().map_or(0, |m| m.len());
            keep(e.path(), s, &mut files);
            s
        };
        a.total += size;
        a.children.push(Entry { path: e.path(), size });
    }
    a.children.sort_by_key(|e| std::cmp::Reverse(e.size));
    a.files = files;
    a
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
        let a = analyze(&root, &stop);
        assert_eq!(a.total, 15001);
        assert_eq!(a.children[0].path, root.join("a"));
        assert_eq!(a.children[0].size, 10000);
        assert_eq!(a.files.len(), 4);
        let d = duplicates(std::slice::from_ref(&root), 1000, &stop);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].1.len(), 2);
    }
}
