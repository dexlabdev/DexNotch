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
        if self.playing && self.dur_ms > 0 {
            let elapsed = self.updated_at.elapsed().as_millis() as i64;
            (self.pos_ms + elapsed).min(self.dur_ms)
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
}

impl MediaService {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MediaSnapshot::default())),
            last_art_key: String::new(),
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

        if let Ok(mut st) = self.state.lock() {
            st.active = !title.is_empty() || playing;
            st.playing = playing;
            st.title = title;
            st.artist = artist;
            st.album = album;
            st.app_id = app_id;
            st.pos_ms = pos_ms;
            st.dur_ms = dur_ms;
            st.updated_at = Instant::now();
            if let Some((bytes, hash)) = new_art {
                st.art_bytes = bytes;
                st.art_hash = hash;
            }
        }
    }

    pub fn send_command(cmd: MediaCommand) {
        std::thread::spawn(move || {
            let Ok(mgr) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .and_then(|op| op.get())
            else {
                return;
            };
            let Ok(session) = mgr.GetCurrentSession() else {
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
        });
    }
}

pub fn spawn_media_poller(state: Arc<Mutex<MediaSnapshot>>) {
    std::thread::spawn(move || {
        let mut svc = MediaService {
            state,
            last_art_key: String::new(),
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
