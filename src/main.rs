#[cfg(feature = "desktop")]
mod gui;
#[cfg(target_os = "linux")]
mod mpris;
mod player;
mod tui;
mod update;
use clify::{
    audiomuse::{AudioMuse, Authentication, Mood, SimilarOptions},
    cache::CacheStats,
    lyrics::Lyrics,
    prefetch::Prefetcher,
    queue::{self, RepeatMode},
    sleep_timer::SleepTimer,
    Album, Artist, CachedAudio, Client, Playlist, SavedQueue, Song,
};
use std::collections::BTreeMap;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] || args == ["-V"] {
        println!("CLIFY {}", update::VERSION);
        return Ok(());
    }
    if args == ["--update"] {
        let (message, _) = update::run()?;
        println!("{message}");
        return Ok(());
    }
    if args == ["--gui"] {
        #[cfg(feature = "desktop")]
        return gui::run().map_err(Into::into);
        #[cfg(not(feature = "desktop"))]
        return Err("Для графического окна запустите cargo run --features desktop -- --gui".into());
    }
    tui::run(&args)
}

#[cfg(feature = "desktop")]
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Library,
    Mix,
    Playlists,
    Settings,
    Queue,
    Lyrics,
}
#[cfg(feature = "desktop")]
#[derive(Clone, Copy, PartialEq)]
enum LibraryView {
    Songs,
    Albums,
    Artists,
}
#[cfg(feature = "desktop")]
#[derive(Clone, Copy, PartialEq)]
enum MixMode {
    Navidrome,
    Wave,
    Track,
    Mood,
    Artist,
    Genre,
}
#[derive(Clone)]
enum WaveSource {
    Genre(String),
    Navidrome(String),
    Track(String, SimilarOptions),
    Mood(String, usize, SimilarOptions),
}
#[derive(Clone, Copy, PartialEq)]
enum AuthMode {
    Login,
    Token,
    None,
}

enum Message {
    Connected(Result<Client, String>),
    Songs(Result<Vec<Song>, String>),
    Albums(usize, Option<String>, Result<Vec<Album>, String>),
    Artists(Result<Vec<Artist>, String>),
    Playlists(Result<Vec<Playlist>, String>),
    Created(Result<(), String>),
    FavoriteUpdated(Result<(), String>, bool),
    Rated(String, u8, Result<(), String>),
    PlaylistUpdated(Result<Vec<Song>, String>),
    PlaylistLoaded(String, Result<Vec<Song>, String>),
    QueueSaved(Result<(), String>),
    QueueLoaded(Result<Option<SavedQueue>, String>),
    Cover(u64, String, Result<Vec<u8>, String>),
    AudioReady(u64, usize, Result<CachedAudio, String>),
    Genres(Result<Vec<String>, String>),
    Lyrics(u64, String, Result<Vec<Lyrics>, String>),
    CacheInfo(Result<CacheStats, String>),
    CacheChanged(Result<(), String>),
    #[cfg(target_os = "linux")]
    Mpris(mpris::Control),
    WaveRefill(u64, Result<Vec<Song>, String>),
    SongDetails(u64, String, Result<Song, String>),
    MuseConnected(Result<(AudioMuse, BTreeMap<String, Vec<Mood>>), String>),
    PlayerResult(u64, PlayerAction, Result<serde_json::Value, String>),
    Position(u64, Result<(f64, f64), String>),
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Preferences {
    palette: usize,
    volume: u8,
    #[serde(default = "default_cache_gib")]
    cache_gib: u8,
    #[serde(default = "default_prefetch")]
    prefetch: bool,
    #[serde(default)]
    repeat: RepeatMode,
    #[serde(default)]
    replay_gain: player::ReplayGain,
}
fn default_cache_gib() -> u8 {
    2
}
fn default_prefetch() -> bool {
    true
}

#[derive(Clone, Copy)]
enum PlayerAction {
    Pause(bool),
    Volume,
    Seek,
}

struct App {
    #[cfg(target_os = "linux")]
    mpris: tokio::sync::mpsc::UnboundedSender<mpris::State>,
    #[cfg(target_os = "linux")]
    last_mpris: Option<mpris::State>,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    client: Option<Client>,
    session_revision: u64,
    server: String,
    username: String,
    password: String,
    #[cfg(feature = "desktop")]
    page: Page,
    busy: bool,
    status: String,
    #[cfg(feature = "desktop")]
    query: String,
    #[cfg(feature = "desktop")]
    library_view: LibraryView,
    albums: Vec<Album>,
    artists: Vec<Artist>,
    album_offset: usize,
    album_artist: Option<String>,
    #[cfg(feature = "desktop")]
    artist_filter: String,
    songs: Vec<Song>,
    playlists: Vec<Playlist>,
    selected: Option<Song>,
    #[cfg(feature = "desktop")]
    cover: Option<eframe::egui::TextureHandle>,
    #[cfg(feature = "desktop")]
    cover_bytes: Option<Vec<u8>>,
    lyrics_song: Option<String>,
    lyrics: Vec<Lyrics>,
    lyrics_index: usize,
    #[cfg(feature = "desktop")]
    playlist_name: String,
    open_playlist: Option<String>,
    mix_count: usize,
    palette: usize,
    player: Option<player::Player>,
    playing_audio: Option<CachedAudio>,
    foreground_cancel: Option<Arc<AtomicBool>>,
    prefetcher: Prefetcher,
    prefetch_enabled: bool,
    cache_gib: u8,
    cache_info: Option<CacheStats>,
    queue: Vec<Song>,
    repeat: RepeatMode,
    replay_gain: player::ReplayGain,
    queue_index: Option<usize>,
    resume_position: Option<(usize, f64)>,
    player_generation: u64,
    paused: bool,
    volume: u8,
    position: f64,
    #[cfg(feature = "desktop")]
    seek_preview: Option<f64>,
    duration: f64,
    position_in_flight: bool,
    position_anchor: Instant,
    loading_audio: bool,
    last_position_request: Instant,
    last_listened_position: Option<f64>,
    listened: f64,
    scrobbled: bool,
    sleep_timer: SleepTimer,
    wave: Option<WaveSource>,
    wave_revision: u64,
    wave_loading: bool,
    genres: Vec<String>,
    genre: String,
    muse: Option<AudioMuse>,
    muse_url: String,
    muse_server: String,
    muse_user: String,
    muse_password: String,
    muse_token: String,
    auth_mode: AuthMode,
    moods: BTreeMap<String, Vec<Mood>>,
    mood_index: usize,
    mood_name: String,
    #[cfg(feature = "desktop")]
    mix_mode: MixMode,
    #[cfg(feature = "desktop")]
    artist: String,
    mix_radius: bool,
    mix_artist_limit: bool,
    mix_mood_filter: bool,
    temperature: f32,
}
impl App {
    fn new(preferences: Option<Preferences>) -> Self {
        let (tx, rx) = mpsc::channel();
        #[cfg(target_os = "linux")]
        let mpris = mpris::start(tx.clone());
        let palette = preferences.as_ref().map(|p| p.palette.min(3)).unwrap_or(0);
        let volume = preferences
            .as_ref()
            .map(|p| p.volume.min(100))
            .unwrap_or(80);
        let cache_gib = preferences
            .as_ref()
            .map(|p| p.cache_gib.clamp(1, 20))
            .unwrap_or(2);
        let prefetch_enabled = preferences.as_ref().map(|p| p.prefetch).unwrap_or(true);
        let repeat = preferences.as_ref().map(|p| p.repeat).unwrap_or_default();
        let replay_gain = preferences
            .as_ref()
            .map(|p| p.replay_gain)
            .unwrap_or_default();
        Self {
            #[cfg(target_os = "linux")]
            mpris,
            #[cfg(target_os = "linux")]
            last_mpris: None,
            tx,
            rx,
            client: None,
            session_revision: 0,
            server: "http://localhost:4533".into(),
            username: String::new(),
            password: String::new(),
            #[cfg(feature = "desktop")]
            page: Page::Library,
            busy: false,
            status: "Подключитесь к Navidrome, чтобы начать".into(),
            #[cfg(feature = "desktop")]
            query: String::new(),
            #[cfg(feature = "desktop")]
            library_view: LibraryView::Songs,
            albums: vec![],
            artists: vec![],
            album_offset: 0,
            album_artist: None,
            #[cfg(feature = "desktop")]
            artist_filter: String::new(),
            songs: vec![],
            playlists: vec![],
            selected: None,
            #[cfg(feature = "desktop")]
            cover: None,
            #[cfg(feature = "desktop")]
            cover_bytes: None,
            lyrics_song: None,
            lyrics: vec![],
            lyrics_index: 0,
            #[cfg(feature = "desktop")]
            playlist_name: String::new(),
            open_playlist: None,
            mix_count: 30,
            palette,
            player: None,
            playing_audio: None,
            foreground_cancel: None,
            prefetcher: Prefetcher::new(),
            prefetch_enabled,
            cache_gib,
            cache_info: None,
            queue: vec![],
            repeat,
            replay_gain,
            queue_index: None,
            resume_position: None,
            player_generation: 0,
            paused: false,
            volume,
            position: 0.0,
            #[cfg(feature = "desktop")]
            seek_preview: None,
            duration: 0.0,
            position_in_flight: false,
            position_anchor: Instant::now(),
            loading_audio: false,
            last_position_request: Instant::now(),
            last_listened_position: None,
            listened: 0.0,
            scrobbled: false,
            sleep_timer: SleepTimer::Off,
            wave: None,
            wave_revision: 0,
            wave_loading: false,
            genres: vec![],
            genre: String::new(),
            muse: None,
            muse_url: "http://localhost:8000".into(),
            muse_server: String::new(),
            muse_user: String::new(),
            muse_password: String::new(),
            muse_token: String::new(),
            auth_mode: AuthMode::Login,
            moods: BTreeMap::new(),
            mood_index: 0,
            mood_name: String::new(),
            #[cfg(feature = "desktop")]
            mix_mode: MixMode::Navidrome,
            #[cfg(feature = "desktop")]
            artist: String::new(),
            mix_radius: true,
            mix_artist_limit: true,
            mix_mood_filter: false,
            temperature: 1.0,
        }
    }
    fn preferences(&self) -> Preferences {
        Preferences {
            palette: self.palette,
            volume: self.volume,
            cache_gib: self.cache_gib,
            prefetch: self.prefetch_enabled,
            repeat: self.repeat,
            replay_gain: self.replay_gain,
        }
    }
    fn spawn(&mut self, work: impl FnOnce() -> Message + Send + 'static) {
        self.busy = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    fn disconnect(&mut self) {
        self.end_wave();
        self.prefetcher.clear();
        self.stop();
        self.client = None;
        self.session_revision = self.session_revision.wrapping_add(1);
        self.muse = None;
        self.password.clear();
        self.muse_password.clear();
        self.muse_token.clear();
        self.moods.clear();
        self.songs.clear();
        self.albums.clear();
        self.artists.clear();
        self.genres.clear();
        self.genre.clear();
        self.cache_info = None;
        #[cfg(feature = "desktop")]
        {
            self.artist_filter.clear();
        }
        self.album_artist = None;
        self.album_offset = 0;
        self.sleep_timer = SleepTimer::Off;
        #[cfg(feature = "desktop")]
        {
            self.library_view = LibraryView::Songs;
        }
        self.playlists.clear();
        self.queue.clear();
        self.queue_index = None;
        self.resume_position = None;
        self.open_playlist = None;
        self.selected = None;
        #[cfg(feature = "desktop")]
        {
            self.cover = None;
        }
        #[cfg(feature = "desktop")]
        {
            self.cover_bytes = None;
        }
        self.lyrics.clear();
        self.lyrics_song = None;
        self.status = "Соединение закрыто".into();
    }
    fn connect(&mut self) {
        let (server, user, pass) = (
            self.server.clone(),
            self.username.clone(),
            self.password.clone(),
        );
        let cache_limit = self.cache_gib as u64 * 1024 * 1024 * 1024;
        self.spawn(move || {
            Message::Connected(Client::new(&server, &user, &pass).and_then(|c| {
                c.ping()?;
                c.set_audio_cache_limit(cache_limit)?;
                Ok(c)
            }))
        });
    }
    fn load_songs(&mut self, query: Option<String>) {
        if let Some(c) = self.client.clone() {
            self.open_playlist = None;
            self.spawn(move || {
                Message::Songs(match query {
                    Some(q) => c.search(&q),
                    None => c.random_songs(),
                })
            });
        }
    }
    fn select(&mut self, song: Song) {
        self.selected = Some(song.clone());
        #[cfg(feature = "desktop")]
        {
            self.cover = None;
            self.cover_bytes = None;
        }
        if let Some(id) = song.cover_art {
            self.load_cover(id);
        } else if let Some(c) = self.client.clone() {
            let id = song.id;
            let revision = self.session_revision;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let result = c.song(&id);
                let _ = tx.send(Message::SongDetails(revision, id, result));
            });
        }
    }
    fn load_cover(&self, id: String) {
        if let Some(c) = self.client.clone() {
            let revision = self.session_revision;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let result = c.cover(&id);
                let _ = tx.send(Message::Cover(revision, id, result));
            });
        }
    }
    fn play(&mut self) {
        self.end_wave();
        if let Some((index, _)) = self.resume_position {
            if self
                .queue
                .get(index)
                .zip(self.selected.as_ref())
                .is_some_and(|(queued, selected)| queued.id == selected.id)
            {
                self.play_index(index);
                return;
            }
            self.resume_position = None;
        }
        if let Some(song) = &self.selected {
            if let Some(index) = self.songs.iter().position(|s| s.id == song.id) {
                self.queue = self.songs.clone();
                self.play_index(index);
                return;
            }
            self.queue = vec![song.clone()];
            self.play_index(0);
        }
    }
    fn end_wave(&mut self) {
        self.wave = None;
        self.wave_loading = false;
        self.wave_revision = self.wave_revision.wrapping_add(1);
    }
    fn start_wave(&mut self, source: WaveSource) {
        self.end_wave();
        self.prefetcher.clear();
        self.stop();
        self.queue.clear();
        self.queue_index = None;
        self.resume_position = None;
        self.wave = Some(source);
        self.status = "Подбираем треки для волны…".into();
        self.refill_wave();
    }
    fn refill_wave(&mut self) {
        if self.wave_loading {
            return;
        }
        let (Some(source), Some(client)) = (self.wave.clone(), self.client.clone()) else {
            return;
        };
        let muse = self.muse.clone();
        let last_id = self.queue.last().map(|s| s.id.clone());
        let tx = self.tx.clone();
        let revision = self.wave_revision;
        self.wave_loading = true;
        std::thread::spawn(move || {
            let result = match source {
                WaveSource::Genre(genre) => client.genre_songs(&genre, 100),
                WaveSource::Navidrome(id) => client.similar(last_id.as_deref().unwrap_or(&id), 100),
                WaveSource::Track(id, options) => muse
                    .ok_or("AudioMuse-AI отключён".to_string())
                    .and_then(|m| m.similar(last_id.as_deref().unwrap_or(&id), None, options)),
                WaveSource::Mood(mood, index, options) => muse
                    .ok_or("AudioMuse-AI отключён".to_string())
                    .and_then(|m| m.similar("", Some((&mood, index)), options)),
            };
            let _ = tx.send(Message::WaveRefill(revision, result));
        });
    }
    fn schedule_prefetch(&self) {
        if !self.prefetch_enabled {
            self.prefetcher.clear();
            return;
        }
        if let (Some(client), Some(index)) = (self.client.clone(), self.queue_index) {
            if let Some(current) = self.queue.get(index) {
                let mut upcoming: Vec<_> = self
                    .queue
                    .iter()
                    .skip(index + 1)
                    .take(20)
                    .map(|s| s.id.clone())
                    .collect();
                if self.wave.is_none() && self.repeat == RepeatMode::All && upcoming.len() < 2 {
                    upcoming.extend(self.queue.iter().take(index).map(|s| s.id.clone()));
                }
                self.prefetcher.schedule(client, &current.id, &upcoming);
            }
        }
    }
    fn play_index(&mut self, index: usize) {
        let (Some(c), Some(song)) = (self.client.clone(), self.queue.get(index).cloned()) else {
            return;
        };
        self.stop();
        if self
            .resume_position
            .is_some_and(|(saved, _)| saved != index)
        {
            self.resume_position = None;
        }
        self.queue_index = Some(index);
        self.loading_audio = true;
        self.status = format!("Подготовка трека: {}", song.title);
        self.select(song.clone());
        let cancelled = Arc::new(AtomicBool::new(false));
        self.foreground_cancel = Some(cancelled.clone());
        self.schedule_prefetch();
        let generation = self.player_generation;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result =
                c.acquire_audio_with_cancel(&song.id, &|| cancelled.load(Ordering::Relaxed));
            let _ = tx.send(Message::AudioReady(generation, index, result));
        });
    }
    fn start_cached(&mut self, index: usize, audio: CachedAudio) {
        let (Some(c), Some(song)) = (self.client.clone(), self.queue.get(index).cloned()) else {
            return;
        };
        match player::Player::start(audio.path(), self.volume, self.replay_gain) {
            Ok(player) => {
                let mpv = player.is_mpv;
                self.player = Some(player);
                self.playing_audio = Some(audio);
                self.queue_index = Some(index);
                self.paused = false;
                self.last_listened_position = None;
                self.listened = 0.0;
                self.scrobbled = false;
                let song_id = song.id.clone();
                std::thread::spawn(move || {
                    let _ = c.scrobble(&song_id, false);
                });
                self.position = 0.0;
                self.position_anchor = Instant::now();
                self.duration = song.duration as f64;
                self.last_position_request = Instant::now() - Duration::from_secs(2);
                self.status = if mpv {
                    format!("Воспроизведение: {}", song.title)
                } else if self
                    .resume_position
                    .take()
                    .is_some_and(|(_, position)| position > 0.0)
                {
                    "ffplay не умеет восстанавливать позицию; трек запущен с начала".into()
                } else {
                    format!(
                        "Воспроизведение через ffplay: {} (для паузы и перемотки установите mpv)",
                        song.title
                    )
                };
            }
            Err(e) => self.status = e,
        }
    }
    fn stop(&mut self) {
        self.player_generation = self.player_generation.wrapping_add(1);
        if let Some(cancelled) = self.foreground_cancel.take() {
            cancelled.store(true, Ordering::Relaxed);
        }
        if let Some(mut p) = self.player.take() {
            p.stop();
            self.status = "Воспроизведение остановлено".into();
        }
        self.playing_audio = None;
        self.paused = false;
        self.loading_audio = false;
        self.position_in_flight = false;
        self.position = 0.0;
        #[cfg(feature = "desktop")]
        {
            self.seek_preview = None;
        }
    }
    fn player_command(&self, action: PlayerAction, command: serde_json::Value) {
        if let Some(ipc) = self.player.as_ref().and_then(|p| p.ipc()) {
            let tx = self.tx.clone();
            let generation = self.player_generation;
            std::thread::spawn(move || {
                let result = player::command(&ipc, command);
                let _ = tx.send(Message::PlayerResult(generation, action, result));
            });
        }
    }
    fn visual_position(&self) -> f64 {
        let elapsed = if self.paused || self.player.is_none() {
            0.0
        } else {
            self.position_anchor.elapsed().as_secs_f64()
        };
        let position = self.position + elapsed;
        if self.duration > 0.0 {
            position.min(self.duration)
        } else {
            position
        }
    }
    fn request_position(&mut self) {
        if self.position_in_flight || self.last_position_request.elapsed() < Duration::from_secs(1)
        {
            return;
        }
        if let Some(ipc) = self.player.as_ref().and_then(|p| p.ipc()) {
            self.position_in_flight = true;
            self.last_position_request = Instant::now();
            let generation = self.player_generation;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let position =
                    player::command(&ipc, serde_json::json!(["get_property", "time-pos"]));
                let result = position.and_then(|p| {
                    let position = p.as_f64().ok_or("mpv ещё загружает трек")?;
                    let duration =
                        player::command(&ipc, serde_json::json!(["get_property", "duration"]))
                            .ok()
                            .and_then(|d| d.as_f64())
                            .unwrap_or(0.0);
                    Ok((position, duration))
                });
                let _ = tx.send(Message::Position(generation, result));
            });
        }
    }
    fn step(&mut self, offset: isize) {
        let Some(current) = self.queue_index else {
            return;
        };
        let next = current
            .checked_add_signed(offset)
            .filter(|i| *i < self.queue.len())
            .or_else(|| {
                if self.wave.is_none() && self.repeat == RepeatMode::All && !self.queue.is_empty() {
                    if offset == 1 {
                        Some(0)
                    } else if offset == -1 {
                        Some(self.queue.len() - 1)
                    } else {
                        None
                    }
                } else {
                    None
                }
            });
        if let Some(index) = next {
            self.play_index(index);
        }
    }
    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Message::PlayerResult(generation, action, result) => {
                    if generation == self.player_generation {
                        match result {
                            Ok(_) => {
                                if let PlayerAction::Pause(value) = action {
                                    if self.paused != value {
                                        self.position = self.visual_position();
                                        self.position_anchor = Instant::now();
                                        self.paused = value;
                                    }
                                }
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                Message::Position(generation, result) => {
                    if generation == self.player_generation {
                        self.position_in_flight = false;
                        if let Ok((position, duration)) = result {
                            if let Some((index, target)) = self.resume_position.take() {
                                if self.queue_index == Some(index) && target > 0.0 {
                                    self.last_listened_position = None;
                                    self.player_command(
                                        PlayerAction::Seek,
                                        serde_json::json!(["seek", target, "absolute+exact"]),
                                    );
                                }
                            }
                            if !self.paused {
                                if let Some(previous) = self.last_listened_position {
                                    let delta = position - previous;
                                    if (0.0..=3.0).contains(&delta) {
                                        self.listened += delta;
                                    }
                                }
                            }
                            self.last_listened_position = Some(position);
                            self.position = position;
                            self.position_anchor = Instant::now();
                            if duration > 0.0 {
                                self.duration = duration;
                            }
                        }
                    }
                }
                #[cfg(target_os = "linux")]
                Message::Mpris(command) => {
                    self.mpris_control(command);
                }
                Message::CacheInfo(result) => {
                    self.busy = false;
                    match result {
                        Ok(info) => {
                            self.cache_info = Some(info);
                            self.status = "Размер кэша обновлён".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::CacheChanged(result) => {
                    self.busy = false;
                    self.cache_info = None;
                    self.status = match result {
                        Ok(()) => "Кэш обновлён".into(),
                        Err(e) => e,
                    };
                }
                Message::Lyrics(revision, id, result) => {
                    if revision != self.session_revision {
                        continue;
                    }
                    self.busy = false;
                    match result {
                        Ok(lyrics) if self.selected.as_ref().is_some_and(|song| song.id == id) => {
                            self.lyrics_song = Some(id);
                            self.lyrics_index = 0;
                            self.status = if lyrics.is_empty() {
                                "Для трека нет текста".into()
                            } else {
                                "Текст песни загружен".into()
                            };
                            self.lyrics = lyrics;
                        }
                        Ok(_) => self.status = "Выбран другой трек".into(),
                        Err(e) => self.status = e,
                    }
                }
                Message::Genres(result) => {
                    self.busy = false;
                    match result {
                        Ok(genres) => {
                            self.genre = genres.first().cloned().unwrap_or_default();
                            self.status = format!("Жанров: {}", genres.len());
                            self.genres = genres;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::WaveRefill(revision, result) => {
                    if revision == self.wave_revision && self.wave.is_some() {
                        self.wave_loading = false;
                        match result {
                            Ok(songs) => {
                                let added = clify::wave_candidates(&self.queue, &songs);
                                if added.is_empty() {
                                    self.end_wave();
                                    self.status = "Для волны больше нет доступных треков".into();
                                } else {
                                    let next = self.queue_index.map(|i| i + 1).unwrap_or(0);
                                    self.queue.extend(added);
                                    self.schedule_prefetch();
                                    if self.player.is_none()
                                        && !self.loading_audio
                                        && next < self.queue.len()
                                    {
                                        self.play_index(next);
                                    }
                                }
                            }
                            Err(e) => {
                                self.end_wave();
                                self.status = format!("Волна остановлена: {e}");
                            }
                        }
                    }
                }
                Message::AudioReady(generation, index, result) => {
                    if generation == self.player_generation {
                        self.loading_audio = false;
                        self.foreground_cancel = None;
                        match result {
                            Ok(audio) => self.start_cached(index, audio),
                            Err(e) => self.status = e,
                        }
                    }
                }
                Message::SongDetails(revision, id, result) => {
                    if revision != self.session_revision {
                        continue;
                    }
                    if let Ok(song) = result {
                        if self.selected.as_ref().is_some_and(|s| s.id == id) {
                            self.selected = Some(song.clone());
                            if let Some(cover) = song.cover_art.clone() {
                                self.load_cover(cover);
                            }
                        }
                        if let Some(index) = self
                            .queue_index
                            .filter(|i| self.queue.get(*i).is_some_and(|s| s.id == id))
                        {
                            if song.duration > 0 && self.duration == 0.0 {
                                self.duration = song.duration as f64;
                            }
                            self.queue[index] = song;
                        }
                    }
                }
                Message::Cover(revision, id, result) => {
                    if revision != self.session_revision {
                        continue;
                    }
                    if self.selected.as_ref().and_then(|s| s.cover_art.as_ref()) == Some(&id) {
                        if let Ok(bytes) = result {
                            #[cfg(feature = "desktop")]
                            {
                                self.cover_bytes = Some(bytes);
                            }
                            #[cfg(not(feature = "desktop"))]
                            let _ = bytes;
                        }
                    }
                }
                Message::MuseConnected(res) => {
                    self.busy = false;
                    match res {
                        Ok((client, moods)) => {
                            self.muse = Some(client);
                            self.mood_name = moods
                                .iter()
                                .find(|(_, v)| !v.is_empty())
                                .map(|(k, _)| k.clone())
                                .unwrap_or_default();
                            self.mood_index = 0;
                            self.moods = moods;
                            self.muse_password.clear();
                            self.muse_token.clear();
                            self.status = "AudioMuse-AI подключён".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::Connected(res) => {
                    self.busy = false;
                    match res {
                        Ok(c) => {
                            self.session_revision = self.session_revision.wrapping_add(1);
                            self.client = Some(c);
                            self.password.clear();
                            self.status = "Подключено к Navidrome".into();
                            self.load_songs(None);
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::Albums(offset, artist, result) => {
                    self.busy = false;
                    match result {
                        Ok(albums) => {
                            self.album_offset = offset;
                            self.album_artist = artist;
                            self.status = format!("Альбомов: {}", albums.len());
                            self.albums = albums;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::Artists(result) => {
                    self.busy = false;
                    match result {
                        Ok(artists) => {
                            self.status = format!("Исполнителей: {}", artists.len());
                            self.artists = artists;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::Songs(res) => {
                    self.busy = false;
                    match res {
                        Ok(s) => {
                            self.status = format!("Загружено треков: {}", s.len());
                            self.songs = s;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::Playlists(res) => {
                    self.busy = false;
                    match res {
                        Ok(p) => {
                            self.status = format!("Плейлистов: {}", p.len());
                            self.playlists = p;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::QueueSaved(result) => {
                    self.busy = false;
                    self.status = match result {
                        Ok(()) => "Очередь сохранена на сервере".into(),
                        Err(e) => e,
                    };
                }
                Message::QueueLoaded(result) => {
                    self.busy = false;
                    match result {
                        Ok(Some(saved)) if !saved.songs.is_empty() => {
                            self.end_wave();
                            self.prefetcher.clear();
                            self.stop();
                            self.queue = saved.songs;
                            let index = saved
                                .current
                                .as_ref()
                                .and_then(|id| self.queue.iter().position(|song| &song.id == id))
                                .unwrap_or(0);
                            self.queue_index = Some(index);
                            self.resume_position = Some((index, saved.position as f64 / 1000.0));
                            self.select(self.queue[index].clone());
                            self.status = "Очередь восстановлена; нажмите PLAY".into();
                        }
                        Ok(_) => self.status = "На сервере нет сохранённой очереди".into(),
                        Err(e) => self.status = e,
                    }
                }
                Message::PlaylistLoaded(id, res) => {
                    self.busy = false;
                    match res {
                        Ok(songs) => {
                            self.status = format!("Загружено треков: {}", songs.len());
                            self.songs = songs;
                            self.open_playlist = Some(id);
                        }
                        Err(e) => {
                            self.open_playlist = None;
                            self.status = e;
                        }
                    }
                }
                Message::PlaylistUpdated(res) => {
                    self.busy = false;
                    match res {
                        Ok(songs) => {
                            self.songs = songs;
                            self.status = "Плейлист обновлён".into();
                        }
                        Err(e) => {
                            self.open_playlist = None;
                            self.status = e;
                        }
                    }
                }
                Message::Rated(id, rating, result) => {
                    self.busy = false;
                    match result {
                        Ok(()) => {
                            if let Some(song) = self.selected.as_mut().filter(|song| song.id == id)
                            {
                                song.user_rating = Some(rating);
                            }
                            for song in self
                                .songs
                                .iter_mut()
                                .chain(self.queue.iter_mut())
                                .filter(|song| song.id == id)
                            {
                                song.user_rating = Some(rating);
                            }
                            self.status = if rating == 0 {
                                "Оценка удалена".into()
                            } else {
                                format!("Оценка: {rating} из 5")
                            };
                        }
                        Err(e) => self.status = e,
                    }
                }
                Message::FavoriteUpdated(res, favorite) => {
                    self.busy = false;
                    self.status = match res {
                        Ok(()) if favorite => "Трек добавлен в избранное".into(),
                        Ok(()) => "Трек удалён из избранного".into(),
                        Err(e) => e,
                    };
                }
                Message::Created(res) => {
                    self.busy = false;
                    self.status = match res {
                        Ok(()) => "Плейлист сохранён на сервере".into(),
                        Err(e) => e,
                    };
                }
            }
        }
        if self.sleep_timer.expired(Instant::now()) {
            self.sleep_timer = SleepTimer::Off;
            self.resume_position = None;
            self.end_wave();
            self.prefetcher.clear();
            self.stop();
            self.status = "Таймер сна остановил воспроизведение".into();
        }
        if !self.scrobbled
            && self.duration > 30.0
            && self.listened >= (self.duration / 2.0).min(240.0)
        {
            if let (Some(client), Some(song)) = (
                self.client.clone(),
                self.queue_index.and_then(|i| self.queue.get(i)),
            ) {
                let id = song.id.clone();
                self.scrobbled = true;
                std::thread::spawn(move || {
                    let _ = client.scrobble(&id, true);
                });
            }
        }
        let outcome = self
            .player
            .as_mut()
            .and_then(|p| p.try_wait().ok().flatten());
        if let Some(status) = outcome {
            self.player = None;
            self.playing_audio = None;
            self.player_generation = self.player_generation.wrapping_add(1);
            self.position_in_flight = false;
            if status.success() && self.sleep_timer == SleepTimer::EndOfTrack {
                self.sleep_timer = SleepTimer::Off;
                self.end_wave();
                self.prefetcher.clear();
                self.status = "Таймер сна остановил воспроизведение".into();
            } else if status.success() {
                let mode = if self.wave.is_some() {
                    RepeatMode::Off
                } else {
                    self.repeat
                };
                if let Some(next) = self
                    .queue_index
                    .and_then(|i| queue::next_after_completion(i, self.queue.len(), mode))
                {
                    self.play_index(next);
                } else if self.wave.is_some() {
                    self.status = "Загружаем продолжение волны…".into();
                    self.refill_wave();
                } else {
                    self.prefetcher.clear();
                    self.status = "Очередь воспроизведена".into();
                }
            } else {
                self.status = "Проигрыватель завершился с ошибкой".into();
            }
        }
        if self.wave.is_some() && !self.loading_audio {
            let removed = queue::trim_history(&mut self.queue, &mut self.queue_index, 200);
            if removed > 0 {
                self.resume_position = self.resume_position.and_then(|(index, position)| {
                    index.checked_sub(removed).map(|index| (index, position))
                });
            }
        }
        if self.wave.is_some()
            && self
                .queue_index
                .is_some_and(|i| self.queue.len().saturating_sub(i + 1) < 5)
        {
            self.refill_wave();
        }
        self.request_position();
        #[cfg(target_os = "linux")]
        self.publish_mpris();
    }
    #[cfg(target_os = "linux")]
    fn track_path(&self) -> String {
        format!("/org/clify/track/t{}", self.player_generation)
    }
    #[cfg(target_os = "linux")]
    fn mpris_control(&mut self, control: mpris::Control) {
        use mpris::Control;
        let mpv = self.player.as_ref().is_some_and(|p| p.is_mpv);
        match control {
            Control::Play if mpv && self.paused => self.player_command(
                PlayerAction::Pause(false),
                serde_json::json!(["set_property", "pause", false]),
            ),
            Control::Play if self.player.is_none() && !self.loading_audio => {
                if let Some(i) = self.queue_index {
                    self.play_index(i);
                } else {
                    self.play();
                }
            }
            Control::Pause if mpv && !self.paused => self.player_command(
                PlayerAction::Pause(true),
                serde_json::json!(["set_property", "pause", true]),
            ),
            Control::PlayPause if mpv => {
                let value = !self.paused;
                self.player_command(
                    PlayerAction::Pause(value),
                    serde_json::json!(["set_property", "pause", value]),
                );
            }
            Control::PlayPause if self.player.is_none() && !self.loading_audio => {
                if let Some(i) = self.queue_index {
                    self.play_index(i);
                } else {
                    self.play();
                }
            }
            Control::Stop => {
                self.resume_position = None;
                self.end_wave();
                self.prefetcher.clear();
                self.stop();
            }
            Control::Next => self.step(1),
            Control::Previous => self.step(-1),
            Control::Seek(offset) if mpv => {
                self.last_listened_position = None;
                self.player_command(
                    PlayerAction::Seek,
                    serde_json::json!(["seek", offset, "relative+exact"]),
                );
            }
            Control::SetPosition(id, position) if mpv && id == self.track_path() => {
                self.last_listened_position = None;
                self.player_command(
                    PlayerAction::Seek,
                    serde_json::json!(["seek", position.max(0.0), "absolute+exact"]),
                );
            }
            Control::Repeat(repeat) => {
                self.repeat = repeat;
                self.schedule_prefetch();
            }
            Control::Volume(volume) if mpv && volume.is_finite() => {
                self.volume = (volume.clamp(0.0, 1.0) * 100.0).round() as u8;
                self.player_command(
                    PlayerAction::Volume,
                    serde_json::json!(["set_property", "volume", self.volume]),
                );
            }
            _ => (),
        }
    }
    #[cfg(target_os = "linux")]
    fn publish_mpris(&mut self) {
        let current = self
            .queue_index
            .and_then(|i| self.queue.get(i))
            .filter(|_| self.player.is_some());
        let cover = current
            .and_then(|song| song.cover_art.as_ref())
            .and_then(|id| self.client.as_ref()?.cached_cover_path(id))
            .and_then(|path| url::Url::from_file_path(path).ok())
            .map(|url| url.to_string());
        let mpv = self.player.as_ref().is_some_and(|p| p.is_mpv);
        let state = mpris::State {
            id: self.track_path(),
            title: current.map(|s| s.title.clone()).unwrap_or_default(),
            artist: current.map(|s| s.artist.clone()).unwrap_or_default(),
            album: current.map(|s| s.album.clone()).unwrap_or_default(),
            art_url: cover,
            duration: self.duration,
            position: self.position,
            volume: self.volume as f64 / 100.0,
            repeat: if self.wave.is_some() {
                RepeatMode::Off
            } else {
                self.repeat
            },
            playing: self.player.is_some(),
            paused: self.paused,
            can_play: self.client.is_some() && (!self.queue.is_empty() || self.selected.is_some()),
            can_pause: mpv,
            can_previous: self.queue_index.is_some_and(|i| {
                i > 0
                    || (self.wave.is_none()
                        && self.repeat == RepeatMode::All
                        && self.queue.len() > 1)
            }),
            can_next: self.queue_index.is_some_and(|i| {
                i + 1 < self.queue.len()
                    || (self.wave.is_none()
                        && self.repeat == RepeatMode::All
                        && self.queue.len() > 1)
            }),
        };
        if self.last_mpris.as_ref() != Some(&state) {
            let _ = self.mpris.send(state.clone());
            self.last_mpris = Some(state);
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.stop();
    }
}
