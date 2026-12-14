// What plays on this PC, from Windows itself (native/Media.cs; the media controls by the volume): Spotify, YouTube in
// a browser, any other player. Blocking calls for the app's worker threads; poll now_playing() and compare.
use std::sync::Mutex;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::DataReader;

fn err(e: windows::core::Error) -> String { e.message() }

static MANAGER: Mutex<Option<Manager>> = Mutex::new(None);

fn manager() -> Result<Manager, String> {
    let mut m = MANAGER.lock().unwrap_or_else(|p| p.into_inner());
    if m.is_none() { *m = Some(Manager::RequestAsync().and_then(|op| op.join()).map_err(err)?) }
    Ok(m.clone().expect("set above"))
}

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == PlaybackStatus::Playing)
}

/// Whatever really plays wins (Spotify first), else what Windows calls current, else any.
fn pick() -> Result<Option<Session>, String> {
    let m = manager()?;
    // by index up to the size read once, never the list's own iterator (see accessories::controllers)
    let list = m.GetSessions().map_err(err)?;
    let all: Vec<Session> = (0..list.Size().unwrap_or(0).min(32)).filter_map(|i| list.GetAt(i).ok()).collect();
    let spotify = |s: &Session| s.SourceAppUserModelId().is_ok_and(|id| id.to_string_lossy().to_lowercase().contains("spotify"));
    Ok(all.iter().filter(|s| is_playing(s)).max_by_key(|s| spotify(s)).cloned().or_else(|| m.GetCurrentSession().ok()).or_else(|| all.first().cloned()))
}

/// Playing, paused or stopped (opening, changing and closed count as stopped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Playing, Paused, Stopped }

/// The current media session.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    /// The player's AppUserModelID ("Spotify.exe", "MSEdge"…).
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: Status,
    pub can_previous: bool,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_seek: bool,
    /// Where it was at updated_at_ms; add the time since while playing.
    pub position_ms: i64,
    pub duration_ms: i64,
    /// When the player last reported the position (Unix ms).
    pub updated_at_ms: i64,
}

// DateTime counts 100 ns ticks from 1601
const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

/// What plays now (None: no player). Blocks for a few ms.
pub fn now_playing() -> Result<Option<NowPlaying>, String> {
    let Some(s) = pick()? else { return Ok(None) };
    let p = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()).map_err(err)?;
    let info = s.GetPlaybackInfo().map_err(err)?;
    let c = info.Controls().map_err(err)?;
    let t = s.GetTimelineProperties().map_err(err)?;
    let text = |r: windows::core::Result<windows::core::HSTRING>| r.map(|h| h.to_string_lossy()).unwrap_or_default();
    let ms = |r: windows::core::Result<windows::Foundation::TimeSpan>| r.map(|d| d.duration / 10_000).unwrap_or(0);
    Ok(Some(NowPlaying {
        app: text(s.SourceAppUserModelId()),
        title: text(p.Title()),
        artist: text(p.Artist()),
        album: text(p.AlbumTitle()),
        status: match info.PlaybackStatus().map_err(err)? {
            PlaybackStatus::Playing => Status::Playing,
            PlaybackStatus::Paused => Status::Paused,
            _ => Status::Stopped,
        },
        can_previous: c.IsPreviousEnabled().unwrap_or(false),
        can_play_pause: c.IsPlayPauseToggleEnabled().unwrap_or(false),
        can_next: c.IsNextEnabled().unwrap_or(false),
        can_seek: c.IsPlaybackPositionEnabled().unwrap_or(false),
        position_ms: ms(t.Position()),
        duration_ms: ms(t.EndTime()) - ms(t.StartTime()),
        updated_at_ms: t.LastUpdatedTime().map(|d| (d.universal_time - UNIX_EPOCH_TICKS) / 10_000).unwrap_or(0),
    }))
}

/// Album art as the player gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    /// "image/png", "image/jpeg"…
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// The current session's cover art (None: there is none). Heavier than now_playing: read it when the song changes.
pub fn cover() -> Result<Option<Cover>, String> {
    let Some(s) = pick()? else { return Ok(None) };
    let p = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()).map_err(err)?;
    let Ok(thumb) = p.Thumbnail() else { return Ok(None) };
    let stream = thumb.OpenReadAsync().and_then(|op| op.join()).map_err(err)?;
    let size = stream.Size().map_err(err)?;
    if size == 0 || size > 4_000_000 { return Ok(None) }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(err)?).map_err(err)?;
    reader.LoadAsync(size as u32).and_then(|op| op.join()).map_err(err)?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).map_err(err)?;
    let mime = stream.ContentType().map(|h| h.to_string_lossy()).ok().filter(|m| !m.is_empty()).unwrap_or_else(|| "image/png".into());
    Ok(Some(Cover { mime, bytes }))
}

/// A media command for the current session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command { PlayPause, Pause, Next, Previous, Seek { ms: i64 } }

/// Sends a command; false when there is no session or the player refused.
pub fn control(cmd: Command) -> Result<bool, String> {
    let Some(s) = pick()? else { return Ok(false) };
    let op = match cmd {
        Command::PlayPause => s.TryTogglePlayPauseAsync(),
        Command::Pause => s.TryPauseAsync(),
        Command::Next => s.TrySkipNextAsync(),
        Command::Previous => s.TrySkipPreviousAsync(),
        Command::Seek { ms } => s.TryChangePlaybackPositionAsync(ms * 10_000),
    };
    op.and_then(|op| op.join()).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_now_playing() {
        // read-only; nothing may be playing
        if let Some(n) = now_playing().unwrap() {
            assert!(n.position_ms >= 0 && n.duration_ms >= 0, "{n:?}");
            if let Some(c) = cover().unwrap() { assert!(!c.bytes.is_empty() && c.mime.starts_with("image/")) }
        }
    }
}
