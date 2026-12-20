use crate::lyrics_service::LyricsService;
use crate::types::{unix_ms_now, BridgeStatus, MediaSessionOption, MediaState, PlaybackStatus, SmtcCommand};
use base64::Engine;
use std::collections::HashSet;
use std::sync::{mpsc, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub enum SmtcInternalMsg {
    Refresh,
    Command(SmtcCommand),
}

pub struct SmtcController {
    state: Arc<Mutex<MediaState>>,
    status: Arc<Mutex<BridgeStatus>>,
    tx: mpsc::Sender<SmtcInternalMsg>,
}

impl SmtcController {
    pub fn start(app: AppHandle, lyrics: Arc<LyricsService>) -> Self {
        let state = Arc::new(Mutex::new(MediaState::default()));
        let status = Arc::new(Mutex::new(BridgeStatus::Starting));
        let (tx, rx) = mpsc::channel::<SmtcInternalMsg>();

        let state_cl = Arc::clone(&state);
        let status_cl = Arc::clone(&status);
        let tx_cl = tx.clone();

        std::thread::spawn(move || {
            run_smtc_thread(app, lyrics, state_cl, status_cl, tx_cl, rx);
        });

        Self { state, status, tx }
    }

    pub fn get_state(&self) -> MediaState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn get_status(&self) -> BridgeStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(BridgeStatus::Starting)
    }

    pub fn send_command(&self, cmd: SmtcCommand) {
        let _ = self.tx.send(SmtcInternalMsg::Command(cmd));
    }

    pub fn restart(&self) {
        let _ = self.tx.send(SmtcInternalMsg::Refresh);
    }
}

const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const YEAR_2000_UNIX_MS: i64 = 946_684_800_000;

pub fn filetime_ticks_to_unix_ms(universal_time: i64, now_ms: i64) -> Option<i64> {
    let unix_ms = (universal_time - FILETIME_UNIX_EPOCH_TICKS).checked_div(10_000)?;
    if unix_ms >= YEAR_2000_UNIX_MS && unix_ms <= now_ms + 5_000 {
        Some(unix_ms)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_timeline_timestamp(
    prev_same_track: bool,
    prev_status: &PlaybackStatus,
    prev_pos_ms: i64,
    prev_last_updated_ms: i64,
    last_raw_smtc_updated_ms: &mut Option<i64>,
    status: &PlaybackStatus,
    position_ms: i64,
    smtc_updated_ms: Option<i64>,
    now_ms: i64,
) -> i64 {
    let raw_changed = smtc_updated_ms != *last_raw_smtc_updated_ms;
    let pos_changed = !prev_same_track || prev_pos_ms != position_ms;
    *last_raw_smtc_updated_ms = smtc_updated_ms;

    if !prev_same_track {
        return smtc_updated_ms
            .filter(|&ts| (now_ms - ts).abs() <= 2_500)
            .unwrap_or(now_ms);
    }

    if *prev_status != PlaybackStatus::Playing && *status == PlaybackStatus::Playing {
        return if raw_changed {
            smtc_updated_ms
                .filter(|&ts| (now_ms - ts).abs() <= 2_000)
                .unwrap_or(now_ms)
        } else {
            now_ms
        };
    }

    if *status == PlaybackStatus::Playing {
        if raw_changed || pos_changed {
            smtc_updated_ms
                .filter(|&ts| (now_ms - ts).abs() <= 3_000)
                .unwrap_or(now_ms)
        } else if prev_last_updated_ms > 0 {
            prev_last_updated_ms
        } else {
            now_ms
        }
    } else {
        now_ms
    }
}

fn friendly_app_name(app_id: &str) -> String {
    let lower = app_id.to_lowercase();
    if lower.contains("spotify") {
        return "Spotify".to_string();
    }
    if lower.contains("chrome") {
        return "Chrome".to_string();
    }
    if lower.contains("msedge") || lower.contains("microsoftedge") {
        return "Edge".to_string();
    }
    if lower.contains("firefox") {
        return "Firefox".to_string();
    }
    if lower.contains("brave") {
        return "Brave".to_string();
    }
    if lower.contains("opera") {
        return "Opera".to_string();
    }
    if lower.contains("vlc") {
        return "VLC".to_string();
    }
    if lower.contains("foobar") {
        return "foobar2000".to_string();
    }
    if lower.contains("musicbee") {
        return "MusicBee".to_string();
    }
    let clean = app_id
        .split(['\\', '/', '!'])
        .last()
        .unwrap_or(app_id)
        .trim_end_matches(".exe");
    if clean.is_empty() {
        "Media Player".to_string()
    } else {
        clean.to_string()
    }
}

fn map_playback_status(
    status: GlobalSystemMediaTransportControlsSessionPlaybackStatus,
) -> PlaybackStatus {
    match status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => PlaybackStatus::Playing,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    }
}

fn read_thumbnail_base64(thumb_ref: &IRandomAccessStreamReference) -> Option<String> {
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()?;
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let _ = reader.Close();
    let _ = stream.Close();
    if bytes.is_empty() {
        return None;
    }
    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn emit_status(app: &AppHandle, status_arc: &Arc<Mutex<BridgeStatus>>, next: BridgeStatus) {
    if let Ok(mut g) = status_arc.lock() {
        *g = next.clone();
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.emit("bridge:status", next);
    }
}

fn run_smtc_thread(
    app: AppHandle,
    lyrics: Arc<LyricsService>,
    state_arc: Arc<Mutex<MediaState>>,
    status_arc: Arc<Mutex<BridgeStatus>>,
    tx: mpsc::Sender<SmtcInternalMsg>,
    rx: mpsc::Receiver<SmtcInternalMsg>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let manager = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|op| op.get())
    {
        Ok(m) => m,
        Err(_) => {
            emit_status(&app, &status_arc, BridgeStatus::Failed);
            unsafe {
                CoUninitialize();
            }
            return;
        }
    };

    emit_status(&app, &status_arc, BridgeStatus::Connected);

    // Subscribe to manager events
    {
        let tx_c = tx.clone();
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::<
            GlobalSystemMediaTransportControlsSessionManager,
            CurrentSessionChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_c.send(SmtcInternalMsg::Refresh);
            Ok(())
        }));
    }
    {
        let tx_s = tx.clone();
        let _ = manager.SessionsChanged(&TypedEventHandler::<
            GlobalSystemMediaTransportControlsSessionManager,
            SessionsChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_s.send(SmtcInternalMsg::Refresh);
            Ok(())
        }));
    }

    // 1-second safety reconciliation ticker
    let tx_tick = tx.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if tx_tick.send(SmtcInternalMsg::Refresh).is_err() {
            break;
        }
    });

    let mut selected_app_id: Option<String> = None;
    let mut ignored_apps: HashSet<String> = HashSet::new();
    let mut tracked_session: Option<GlobalSystemMediaTransportControlsSession> = None;
    let mut tracked_app_id = String::new();
    let mut cached_thumb_key = String::new();
    let mut cached_thumb_b64: Option<String> = None;
    let mut last_raw_smtc_updated_ms: Option<i64> = None;

    let do_snapshot = |force_thumb: bool,
                           selected_app_id: &Option<String>,
                           ignored_apps: &HashSet<String>,
                           tracked_session: &mut Option<GlobalSystemMediaTransportControlsSession>,
                           tracked_app_id: &mut String,
                           cached_thumb_key: &mut String,
                           cached_thumb_b64: &mut Option<String>,
                           last_raw_smtc_updated_ms: &mut Option<i64>| {
        let Ok(sessions) = manager.GetSessions() else {
            return;
        };
        let mut available = Vec::new();
        let mut all_sessions = Vec::new();
        for s in sessions {
            let id = s
                .SourceAppUserModelId()
                .map(|h| h.to_string())
                .unwrap_or_default();
            if id.is_empty() || ignored_apps.contains(&id.to_lowercase()) {
                continue;
            }
            available.push(MediaSessionOption {
                id: id.clone(),
                name: friendly_app_name(&id),
            });
            all_sessions.push((id, s));
        }

        let current_sys = manager.GetCurrentSession().ok();
        let current_sys_id = current_sys
            .as_ref()
            .and_then(|s| s.SourceAppUserModelId().ok())
            .map(|h| h.to_string())
            .unwrap_or_default();

        let target = if let Some(ref sel) = selected_app_id {
            all_sessions
                .iter()
                .find(|(id, _)| id.eq_ignore_ascii_case(sel))
                .map(|(id, s)| (id.clone(), s.clone()))
        } else {
            None
        }
        .or_else(|| {
            // Prefer playing session
            all_sessions
                .iter()
                .find(|(_, s)| {
                    s.GetPlaybackInfo()
                        .ok()
                        .and_then(|p| p.PlaybackStatus().ok())
                        == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                })
                .map(|(id, s)| (id.clone(), s.clone()))
        })
        .or_else(|| {
            all_sessions
                .iter()
                .find(|(id, _)| id == &current_sys_id)
                .map(|(id, s)| (id.clone(), s.clone()))
        })
        .or_else(|| all_sessions.first().map(|(id, s)| (id.clone(), s.clone())));

        if let Some((ref target_id, ref target_sess)) = target {
            if tracked_app_id != target_id || tracked_session.is_none() {
                *tracked_app_id = target_id.clone();
                *tracked_session = Some(target_sess.clone());

                let tx_m = tx.clone();
                let _ = target_sess.MediaPropertiesChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSession,
                    MediaPropertiesChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_m.send(SmtcInternalMsg::Refresh);
                    Ok(())
                }));
                let tx_p = tx.clone();
                let _ = target_sess.PlaybackInfoChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSession,
                    PlaybackInfoChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_p.send(SmtcInternalMsg::Refresh);
                    Ok(())
                }));
                let tx_t = tx.clone();
                let _ = target_sess.TimelinePropertiesChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSession,
                    TimelinePropertiesChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_t.send(SmtcInternalMsg::Refresh);
                    Ok(())
                }));
            }
        } else {
            tracked_app_id.clear();
            *tracked_session = None;
        }

        let next_state = if let Some((ref source_id, ref sess)) = target {
            let props = sess
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|op| op.get().ok());
            let title = props
                .as_ref()
                .and_then(|p| p.Title().ok())
                .map(|h| h.to_string())
                .unwrap_or_default();
            let artist = props
                .as_ref()
                .and_then(|p| p.Artist().ok())
                .map(|h| h.to_string())
                .unwrap_or_default();
            let album = props
                .as_ref()
                .and_then(|p| p.AlbumTitle().ok())
                .map(|h| h.to_string())
                .unwrap_or_default();

            let thumb_key = format!("{source_id}::{title}::{artist}::{album}");
            if force_thumb || *cached_thumb_key != thumb_key {
                *cached_thumb_key = thumb_key.clone();
                *cached_thumb_b64 = props
                    .as_ref()
                    .and_then(|p| p.Thumbnail().ok())
                    .and_then(|r| read_thumbnail_base64(&r));
            }

            let playback = sess.GetPlaybackInfo().ok();
            let status = playback
                .as_ref()
                .and_then(|p| p.PlaybackStatus().ok())
                .map(map_playback_status)
                .unwrap_or(PlaybackStatus::Stopped);
            let playback_rate = playback
                .as_ref()
                .and_then(|p| p.PlaybackRate().ok())
                .and_then(|r| r.Value().ok())
                .filter(|&v| v.is_finite() && v > 0.0)
                .unwrap_or(1.0);
            let controls = playback.as_ref().and_then(|p| p.Controls().ok());
            let can_seek = controls
                .as_ref()
                .and_then(|c| c.IsPlaybackPositionEnabled().ok())
                .unwrap_or(false);
            let can_prev = controls
                .as_ref()
                .and_then(|c| c.IsPreviousEnabled().ok())
                .unwrap_or(false);
            let can_next = controls
                .as_ref()
                .and_then(|c| c.IsNextEnabled().ok())
                .unwrap_or(false);

            let timeline = sess.GetTimelineProperties().ok();
            let start_ticks = timeline
                .as_ref()
                .and_then(|t| t.StartTime().ok())
                .map(|d| d.Duration)
                .unwrap_or(0);
            let end_ticks = timeline
                .as_ref()
                .and_then(|t| t.EndTime().ok())
                .map(|d| d.Duration)
                .unwrap_or(0);
            let pos_ticks = timeline
                .as_ref()
                .and_then(|t| t.Position().ok())
                .map(|d| d.Duration)
                .unwrap_or(0);

            let duration_ms = ((end_ticks - start_ticks) / 10_000).max(0);
            let mut position_ms = ((pos_ticks - start_ticks) / 10_000).max(0);
            if duration_ms > 0 && position_ms > duration_ms {
                position_ms = duration_ms;
            }

            let now_ms = unix_ms_now();
            let smtc_updated_ms = timeline
                .as_ref()
                .and_then(|t| t.LastUpdatedTime().ok())
                .and_then(|dt| filetime_ticks_to_unix_ms(dt.UniversalTime, now_ms));

            let (prev_same_track, prev_status, prev_pos_ms, prev_last_updated_ms) =
                if let Ok(prev) = state_arc.lock() {
                    (
                        prev.source_app_id == *source_id
                            && prev.title == title
                            && prev.artist == artist
                            && prev.duration_ms == duration_ms,
                        prev.status.clone(),
                        prev.position_ms,
                        prev.last_updated_unix_ms,
                    )
                } else {
                    (false, PlaybackStatus::Stopped, 0, 0)
                };

            let last_updated_unix_ms = resolve_timeline_timestamp(
                prev_same_track,
                &prev_status,
                prev_pos_ms,
                prev_last_updated_ms,
                last_raw_smtc_updated_ms,
                &status,
                position_ms,
                smtc_updated_ms,
                now_ms,
            );

            MediaState {
                title,
                artist,
                album,
                source_app_id: source_id.clone(),
                available_sessions: available,
                thumbnail_base64: cached_thumb_b64.clone(),
                thumbnail_key: thumb_key,
                status,
                position_ms,
                duration_ms,
                last_updated_unix_ms,
                playback_rate,
                is_auto_selected: selected_app_id.is_none(),
                can_seek,
                can_prev,
                can_next,
            }
        } else {
            cached_thumb_key.clear();
            *cached_thumb_b64 = None;
            *last_raw_smtc_updated_ms = None;
            MediaState {
                available_sessions: available,
                last_updated_unix_ms: unix_ms_now(),
                is_auto_selected: selected_app_id.is_none(),
                ..Default::default()
            }
        };

        let changed = {
            if let Ok(mut g) = state_arc.lock() {
                if !force_thumb && *g == next_state {
                    false
                } else {
                    *g = next_state.clone();
                    true
                }
            } else {
                true
            }
        };
        if !changed {
            return;
        }
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.emit("smtc:state", &next_state);
        }
        let lyrics_cl = Arc::clone(&lyrics);
        tauri::async_runtime::spawn(async move {
            lyrics_cl.handle_media_state(&next_state).await;
        });
    };

    do_snapshot(
        true,
        &selected_app_id,
        &ignored_apps,
        &mut tracked_session,
        &mut tracked_app_id,
        &mut cached_thumb_key,
        &mut cached_thumb_b64,
        &mut last_raw_smtc_updated_ms,
    );

    while let Ok(msg) = rx.recv() {
        match msg {
            SmtcInternalMsg::Refresh => {
                do_snapshot(
                    false,
                    &selected_app_id,
                    &ignored_apps,
                    &mut tracked_session,
                    &mut tracked_app_id,
                    &mut cached_thumb_key,
                    &mut cached_thumb_b64,
                    &mut last_raw_smtc_updated_ms,
                );
            }
            SmtcInternalMsg::Command(cmd) => match cmd {
                SmtcCommand::Toggle => {
                    if let Some(ref sess) = tracked_session {
                        let _ = sess.TryTogglePlayPauseAsync().and_then(|op| op.get());
                    }
                }
                SmtcCommand::Play => {
                    if let Some(ref sess) = tracked_session {
                        let _ = sess.TryPlayAsync().and_then(|op| op.get());
                    }
                }
                SmtcCommand::Pause => {
                    if let Some(ref sess) = tracked_session {
                        let _ = sess.TryPauseAsync().and_then(|op| op.get());
                    }
                }
                SmtcCommand::Next => {
                    if let Some(ref sess) = tracked_session {
                        let _ = sess.TrySkipNextAsync().and_then(|op| op.get());
                    }
                }
                SmtcCommand::Prev => {
                    if let Some(ref sess) = tracked_session {
                        let _ = sess.TrySkipPreviousAsync().and_then(|op| op.get());
                    }
                }
                SmtcCommand::Seek { position_ms } => {
                    if let Some(ref sess) = tracked_session {
                        let ticks = position_ms.max(0) * 10_000;
                        let _ = sess
                            .TryChangePlaybackPositionAsync(ticks)
                            .and_then(|op| op.get());
                    }
                }
                SmtcCommand::SelectSession { source_app_id } => {
                    selected_app_id = if source_app_id.trim().is_empty() {
                        None
                    } else {
                        Some(source_app_id)
                    };
                    do_snapshot(
                        true,
                        &selected_app_id,
                        &ignored_apps,
                        &mut tracked_session,
                        &mut tracked_app_id,
                        &mut cached_thumb_key,
                        &mut cached_thumb_b64,
                        &mut last_raw_smtc_updated_ms,
                    );
                }
                SmtcCommand::SetIgnoredApps { source_app_ids } => {
                    ignored_apps = source_app_ids.into_iter().map(|s| s.to_lowercase()).collect();
                    do_snapshot(
                        false,
                        &selected_app_id,
                        &ignored_apps,
                        &mut tracked_session,
                        &mut tracked_app_id,
                        &mut cached_thumb_key,
                        &mut cached_thumb_b64,
                        &mut last_raw_smtc_updated_ms,
                    );
                }
                SmtcCommand::Refresh => {
                    do_snapshot(
                        true,
                        &selected_app_id,
                        &ignored_apps,
                        &mut tracked_session,
                        &mut tracked_app_id,
                        &mut cached_thumb_key,
                        &mut cached_thumb_b64,
                        &mut last_raw_smtc_updated_ms,
                    );
                }
            },
        }
    }

    unsafe {
        CoUninitialize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_filetime_ticks_safely() {
        let now_ms = 1_797_354_684_000;
        let valid_ticks = FILETIME_UNIX_EPOCH_TICKS + (now_ms - 3_500) * 10_000;
        assert_eq!(filetime_ticks_to_unix_ms(valid_ticks, now_ms), Some(now_ms - 3_500));
        assert_eq!(filetime_ticks_to_unix_ms(0, now_ms), None);
        assert_eq!(filetime_ticks_to_unix_ms(FILETIME_UNIX_EPOCH_TICKS + (now_ms + 60_000) * 10_000, now_ms), None);
    }

    #[test]
    fn resume_with_stale_timestamp_anchors_to_now_and_sticks() {
        let stale_ts = 1_797_354_000_000;
        let resume_now = stale_ts + 15_000;
        let mut last_raw = Some(stale_ts);

        let anchored = resolve_timeline_timestamp(
            true,
            &PlaybackStatus::Paused,
            45_000,
            stale_ts,
            &mut last_raw,
            &PlaybackStatus::Playing,
            45_000,
            Some(stale_ts),
            resume_now,
        );
        assert_eq!(anchored, resume_now);

        let tick_later = resolve_timeline_timestamp(
            true,
            &PlaybackStatus::Playing,
            45_000,
            anchored,
            &mut last_raw,
            &PlaybackStatus::Playing,
            45_000,
            Some(stale_ts),
            resume_now + 1_000,
        );
        assert_eq!(tick_later, resume_now);
    }

    #[test]
    fn genuine_seek_updates_timestamp() {
        let prev_ts = 1_797_354_000_000;
        let seek_now = prev_ts + 20_000;
        let fresh_ts = seek_now - 150;
        let mut last_raw = Some(prev_ts);

        let updated = resolve_timeline_timestamp(
            true,
            &PlaybackStatus::Playing,
            45_000,
            prev_ts,
            &mut last_raw,
            &PlaybackStatus::Playing,
            120_000,
            Some(fresh_ts),
            seek_now,
        );
        assert_eq!(updated, fresh_ts);
    }
}
