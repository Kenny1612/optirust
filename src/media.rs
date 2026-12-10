//! Lecture en cours (Spotify, Deezer, YouTube dans le navigateur, lecteur Windows…) via les
//! contrôles multimédias de Windows: titre, artiste, pochette, position, et commandes.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// Application qui joue (« Spotify », « Chrome »…).
    pub app: String,
    pub playing: bool,
    /// Secondes.
    pub position: f64,
    pub duration: f64,
}

impl Track {
    /// Ce qui identifie un morceau (le flyout s'affiche quand il change).
    pub fn key(&self) -> (&str, &str) {
        (&self.title, &self.artist)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Prev,
    Toggle,
    Next,
    /// Position en secondes.
    Seek(f64),
}

/// Nom lisible de l'application à partir de son identifiant Windows.
pub fn app_name(id: &str) -> String {
    let l = id.to_lowercase();
    for (needle, name) in [
        ("spotify", "Spotify"),
        ("deezer", "Deezer"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("zunemusic", "Lecteur multimédia"),
        ("vlc", "VLC"),
        ("applemusic", "Apple Music"),
        ("tidal", "Tidal"),
    ] {
        if l.contains(needle) {
            return name.into();
        }
    }
    id.rsplit(['!', '\\']).next().unwrap_or(id).trim_end_matches(".exe").trim_end_matches(".EXE").to_string()
}

#[cfg(windows)]
pub use win::Media;

#[cfg(windows)]
mod win {
    use super::*;
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode},
        Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    };

    const COVER: u32 = 96;

    pub struct Media {
        mgr: Manager,
    }

    impl Media {
        pub fn new() -> Option<Self> {
            Some(Media { mgr: Manager::RequestAsync().ok()?.join().ok()? })
        }

        pub fn current(&self) -> Option<Track> {
            let s = self.mgr.GetCurrentSession().ok()?;
            let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == Status::Playing);
            let (mut position, mut duration) = (0.0, 0.0);
            if let Ok(t) = s.GetTimelineProperties() {
                let secs = |ticks: i64| ticks as f64 / 1e7;
                duration = t.EndTime().map_or(0.0, |d| secs(d.Duration));
                position = t.Position().map_or(0.0, |p| secs(p.Duration));
                // Windows ne met à jour la position qu'aux événements: on ajoute le temps écoulé depuis.
                if playing && let Ok(at) = t.LastUpdatedTime() {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64 / 100) + 116_444_736_000_000_000;
                    position += secs((now - at.UniversalTime).max(0));
                }
                if duration > 0.0 {
                    position = position.min(duration);
                }
            }
            Some(Track {
                title: props.Title().map(|t| t.to_string()).unwrap_or_default(),
                artist: props.Artist().map(|t| t.to_string()).unwrap_or_default(),
                app: s.SourceAppUserModelId().map(|t| app_name(&t.to_string())).unwrap_or_default(),
                playing,
                position,
                duration,
            })
        }

        /// Pochette en RGBA, carrée, 96×96.
        pub fn cover(&self) -> Option<(Vec<u8>, u32, u32)> {
            let s = self.mgr.GetCurrentSession().ok()?;
            let thumb = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Thumbnail().ok()?;
            let stream = thumb.OpenReadAsync().ok()?.join().ok()?;
            let dec = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
            let t = BitmapTransform::new().ok()?;
            t.SetScaledWidth(COVER).ok()?;
            t.SetScaledHeight(COVER).ok()?;
            let px = dec
                .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Straight, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)
                .ok()?
                .join()
                .ok()?
                .DetachPixelData()
                .ok()?;
            Some((px.to_vec(), COVER, COVER))
        }

        pub fn send(&self, c: Cmd) {
            let Ok(s) = self.mgr.GetCurrentSession() else { return };
            let op = match c {
                Cmd::Prev => s.TrySkipPreviousAsync(),
                Cmd::Toggle => s.TryTogglePlayPauseAsync(),
                Cmd::Next => s.TrySkipNextAsync(),
                Cmd::Seek(secs) => s.TryChangePlaybackPositionAsync((secs * 1e7) as i64),
            };
            if let Ok(op) = op {
                let _ = op.join();
            }
        }
    }
}

/// Hors Windows: un morceau fictif, pour l'aperçu.
#[cfg(not(windows))]
pub struct Media {
    start: std::time::Instant,
}

#[cfg(not(windows))]
impl Media {
    pub fn new() -> Option<Self> {
        Some(Media { start: std::time::Instant::now() })
    }

    pub fn current(&self) -> Option<Track> {
        let t = self.start.elapsed().as_secs_f64();
        let n = (t / 20.0) as usize % 2;
        Some(Track {
            title: ["Morceau de démo", "Second titre"][n].into(),
            artist: "Artiste".into(),
            app: "Spotify".into(),
            playing: true,
            position: t % 20.0,
            duration: 152.0,
        })
    }

    pub fn cover(&self) -> Option<(Vec<u8>, u32, u32)> {
        let n = 96u32;
        let px = (0..n * n).flat_map(|i| [(i % n * 2) as u8, 60, (i / n * 2) as u8, 255]).collect();
        Some((px, n, n))
    }

    pub fn send(&self, _: Cmd) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_names() {
        assert_eq!(super::app_name("Spotify.exe"), "Spotify");
        assert_eq!(super::app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(super::app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Lecteur multimédia");
        assert_eq!(super::app_name(r"C:\Apps\Foobar2000.exe"), "Foobar2000");
    }
}
