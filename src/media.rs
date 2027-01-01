use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;

#[derive(Debug, Clone)]
pub struct MediaSnapshot {
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app_id: String,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub art_bytes: Vec<u8>,
    pub art_hash: u64,
    pub updated_at: Instant,
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            playing: false,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            app_id: String::new(),
            pos_ms: 0,
            dur_ms: 0,
            art_bytes: Vec::new(),
            art_hash: 0,
            updated_at: Instant::now(),
        }
    }
}

impl MediaSnapshot {
    pub fn estimated_pos_ms(&self) -> i64 {
        if self.playing {
            let elapsed = self.updated_at.elapsed().as_millis() as i64;
            let pos = self.pos_ms + elapsed;
            if self.dur_ms > 0 { pos.min(self.dur_ms) } else { pos }
        } else {
            self.pos_ms
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    TogglePlayPause,
    Pause,
    Next,
    Previous,
    SeekMs(i64),
}

pub struct MediaService {
    pub state: Arc<Mutex<MediaSnapshot>>,
    last_art_key: String,
    last_tl_key: String,
    last_raw_pos_ms: i64,
    last_playing: bool,
    anchor_pos_ms: i64,
    anchor_at: Instant,
}

impl MediaService {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MediaSnapshot::default())),
            last_art_key: String::new(),
            last_tl_key: String::new(),
            last_raw_pos_ms: -1,
            last_playing: false,
            anchor_pos_ms: 0,
            anchor_at: Instant::now(),
        }
    }

    pub fn friendly_source_name(app_id: &str) -> &'static str {
        let lower = app_id.to_ascii_lowercase();
        if lower.contains("spotify") {
            "Spotify"
        } else if lower.contains("ytmusic") || lower.contains("youtube") {
            "YouTube Music"
        } else if lower.contains("applemusic") || lower.contains("itunes") {
            "Apple Music"
        } else if lower.contains("msedge") {
            "Edge"
        } else if lower.contains("chrome") {
            "Chrome"
        } else if lower.contains("firefox") {
            "Firefox"
        } else if lower.contains("zunemusic") || lower.contains("mediaplayer") {
            "Media Player"
        } else if lower.contains("tidal") {
            "TIDAL"
        } else if lower.contains("foobar") {
            "foobar2000"
        } else if lower.contains("vlc") {
            "VLC"
        } else {
            "Playlist"
        }
    }

    pub fn open_media_or_playlist(app_id: &str, custom_url: &str) {
        let custom = custom_url.trim();
        if !custom.is_empty() {
            crate::system::open_target(custom);
            return;
        }
        let lower = app_id.to_ascii_lowercase();
        if lower.contains("spotify") {
            crate::system::open_target("spotify:collection:tracks");
        } else if lower.contains("applemusic") || lower.contains("itunes") {
            crate::system::open_target("https://music.apple.com/library/playlists");
        } else if lower.contains("chrome") || lower.contains("msedge") || lower.contains("firefox") || lower.contains("youtube") {
            crate::system::open_target("https://music.youtube.com/library/playlists");
        } else {
            crate::system::open_target("https://open.spotify.com/collection/tracks");
        }
    }

    pub fn poll(&mut self) {
        let Ok(mgr) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.get())
        else {
            return;
        };

        let Ok(session) = mgr.GetCurrentSession() else {
            if let Ok(mut st) = self.state.lock() {
                if st.active {
                    *st = MediaSnapshot::default();
                }
            }
            return;
        };

        let app_id = session
            .SourceAppUserModelId()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();

        let playing = session
            .GetPlaybackInfo()
            .and_then(|p| p.PlaybackStatus())
            .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);

        let (pos_ms, dur_ms) = session
            .GetTimelineProperties()
            .map(|t| {
                let pos = t.Position().map(|d| d.Duration / 10_000).unwrap_or(0);
                let end = t.EndTime().map(|d| d.Duration / 10_000).unwrap_or(0);
                let start = t.StartTime().map(|d| d.Duration / 10_000).unwrap_or(0);
                ((pos - start).max(0), (end - start).max(0))
            })
            .unwrap_or((0, 0));

        let Ok(props) = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.get())
        else {
            return;
        };

        let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
        let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
        let album = props.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();

        let art_key = format!("{}|{}|{}", title, artist, album);
        let mut new_art: Option<(Vec<u8>, u64)> = None;

        if art_key != self.last_art_key && !title.is_empty() {
            self.last_art_key = art_key;
            if let Ok(thumb) = props.Thumbnail() {
                if let Ok(stream) = thumb.OpenReadAsync().and_then(|op| op.get()) {
                    let size = stream.Size().unwrap_or(0) as u32;
                    if size > 0 && size < 4 * 1024 * 1024 {
                        if let Ok(reader) = DataReader::CreateDataReader(&stream) {
                            if reader.LoadAsync(size).and_then(|op| op.get()).is_ok() {
                                let mut buf = vec![0u8; size as usize];
                                if reader.ReadBytes(&mut buf).is_ok() {
                                    let h = simple_hash(&buf);
                                    new_art = Some((buf, h));
                                }
                            }
                        }
                    }
                }
            }
            if new_art.is_none() {
                new_art = Some((Vec::new(), 0));
            }
        }

        let now = Instant::now();
        let tl_key = format!("{}|{}|{}", title, artist, album);
        let track_changed = tl_key != self.last_tl_key;
        if track_changed {
            self.last_tl_key = tl_key;
            self.last_raw_pos_ms = pos_ms;
            self.last_playing = playing;
            self.anchor_pos_ms = pos_ms;
            self.anchor_at = now;
        } else if playing != self.last_playing {
            // Transitioning play<->pause: snapshot elapsed cleanly before updating anchor.
            let prev_est = if self.last_playing {
                let p = self.anchor_pos_ms + now.duration_since(self.anchor_at).as_millis() as i64;
                if dur_ms > 0 { p.min(dur_ms) } else { p }
            } else {
                self.anchor_pos_ms
            };
            self.last_playing = playing;
            let raw_moved = (pos_ms - self.last_raw_pos_ms).abs() > 800;
            self.last_raw_pos_ms = pos_ms;
            self.anchor_pos_ms = if pos_ms > 0 && raw_moved { pos_ms } else { prev_est.max(pos_ms) };
            self.anchor_at = now;
        } else if playing {
            // Keep smooth monotonic clock when SMTC Position stalls between periodic pushes.
            let est = self.anchor_pos_ms + now.duration_since(self.anchor_at).as_millis() as i64;
            let raw_changed = pos_ms != self.last_raw_pos_ms;
            let seek_jump = raw_changed && (pos_ms - est).abs() > 1800;
            if raw_changed {
                self.last_raw_pos_ms = pos_ms;
                if seek_jump || pos_ms > est {
                    self.anchor_pos_ms = pos_ms;
                    self.anchor_at = now;
                }
            }
        } else if pos_ms != self.last_raw_pos_ms {
            self.last_raw_pos_ms = pos_ms;
            self.anchor_pos_ms = pos_ms;
            self.anchor_at = now;
        }

        if let Ok(mut st) = self.state.lock() {
            st.active = !title.is_empty() || playing;
            st.playing = playing;
            st.title = title;
            st.artist = artist;
            st.album = album;
            st.app_id = app_id;
            st.pos_ms = self.anchor_pos_ms;
            st.dur_ms = dur_ms;
            st.updated_at = self.anchor_at;
            if let Some((bytes, hash)) = new_art {
                st.art_bytes = bytes;
                st.art_hash = hash;
            }
        }
    }

    pub fn send_command(cmd: MediaCommand) {
        std::thread::spawn(move || {
            let hr = unsafe {
                windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                )
            };
            let _uninit = hr == windows::Win32::Foundation::S_OK
                || hr == windows::Win32::Foundation::S_FALSE;
            let Ok(mgr) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .and_then(|op| op.get())
            else {
                if _uninit {
                    unsafe { windows::Win32::System::Com::CoUninitialize(); }
                }
                return;
            };
            let Ok(session) = mgr.GetCurrentSession() else {
                if _uninit {
                    unsafe { windows::Win32::System::Com::CoUninitialize(); }
                }
                return;
            };
            match cmd {
                MediaCommand::TogglePlayPause => {
                    let _ = session.TryTogglePlayPauseAsync().and_then(|op| op.get());
                }
                MediaCommand::Pause => {
                    let _ = session.TryPauseAsync().and_then(|op| op.get());
                }
                MediaCommand::Next => {
                    let _ = session.TrySkipNextAsync().and_then(|op| op.get());
                }
                MediaCommand::Previous => {
                    let _ = session.TrySkipPreviousAsync().and_then(|op| op.get());
                }
                MediaCommand::SeekMs(ms) => {
                    let ticks = ms.max(0) * 10_000;
                    let _ = session.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.get());
                }
            }
            if _uninit {
                unsafe { windows::Win32::System::Com::CoUninitialize(); }
            }
        });
    }
}

pub fn spawn_media_poller(state: Arc<Mutex<MediaSnapshot>>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
        }
        let mut svc = MediaService {
            state,
            last_art_key: String::new(),
            last_tl_key: String::new(),
            last_raw_pos_ms: -1,
            last_playing: false,
            anchor_pos_ms: 0,
            anchor_at: Instant::now(),
        };
        loop {
            svc.poll();
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn simple_hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
