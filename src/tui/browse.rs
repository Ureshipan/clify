use super::*;

#[derive(Clone, Copy)]
enum Action {
    ToggleAutoUpdate,
    CheckUpdate,
    Edit(Field),
    Connect,
    Songs,
    Random,
    Albums(usize),
    Artists,
    Favorites,
    FavoriteMix,
    Show(View),
    Auth,
    ConnectMuse,
    TrackWave(bool),
    GenreList,
    MoodList,
    AddQueue,
    Star(bool),
    Lyrics,
    Palette,
    Radius,
    ArtistLimit,
    MoodFilter,
    Prefetch,
    Repeat,
    Gain,
    Timer,
    ClearCache,
    CacheInfo,
    SaveQueue,
    LoadQueue,
    Shuffle,
    Move(isize),
    RemoveQueue,
    AddToPlaylist,
    RemoveFromPlaylist,
    ArtistMix,
    Quit,
    Logout,
}
type Menu = Vec<(String, Action)>;

const HELP: &[&str] = &[
    "НАВИГАЦИЯ",
    "v    WIRED / вернуться",
    "WIRED: m — слой, h — заморозить прибор",
    "Карта: j / k — станция, Enter — настроиться",
    "DIAL: [ / ] — частота, Enter — принять радиограмму",
    "1–5 / Tab / Shift+Tab    Перейти в раздел",
    "↑ ↓ / k j    Выбрать строку",
    "PgUp / PgDn / Home / End    Листать список",
    "Enter    Открыть или воспроизвести",
    "Esc / Backspace    Назад",
    "/    Поиск треков",
    "a    Действия с выбранной строкой",
    "ПЛЕЕР",
    "Пробел    Пауза или продолжить",
    "p / n    Предыдущий / следующий",
    "← →    Перемотать на 5 секунд",
    "+ / −    Громкость",
    "x    Остановить",
    "МЫШЬ",
    "Клик    Выбрать трек или открыть пункт",
    "Двойной клик    Воспроизвести трек",
    "Колесо    Прокрутить список",
    "Клик по шкале    Перемотать (mpv)",
    "ВВОД",
    "← → / Home / End    Переместить курсор",
    "Ctrl+U    Очистить поле",
    "Enter    Сохранить поле",
    "Esc    Отменить ввод",
    "? / F1    Справка",
    "F2    Полный текст строки статуса",
    "q / Ctrl+C    Выйти",
];

impl Screen {
    fn menu(&self, a: &App) -> Menu {
        use Action::*;
        let item = |s: &str, cmd| (s.to_string(), cmd);
        let field = |f: Field, s: &str| item(&format!("{}   {}", f.label(), s), Edit(f));
        let secret = |v: &str| {
            if v.is_empty() {
                "—"
            } else {
                "••••••"
            }
        };
        match self.view {
            View::Login => vec![
                field(Field::Server, &a.server),
                field(Field::User, &a.username),
                field(Field::Password, secret(&a.password)),
                item("Войти в Navidrome", Connect),
            ],
            View::Library => vec![
                item("Треки текущей подборки", Songs),
                item("Поиск по медиатеке   /", Edit(Field::Search)),
                item("Альбомы", Albums(0)),
                item("Исполнители", Artists),
                item("Избранные треки", Favorites),
                item("Случайные треки", Random),
            ],
            View::Wave => {
                let mut m = vec![
                    item("Волна по жанру", GenreList),
                    item("Волна по треку · Navidrome", TrackWave(false)),
                    item("Микс из избранного", FavoriteMix),
                ];
                if a.muse.is_some() {
                    m.extend([
                        item("Волна по настроению · AudioMuse", MoodList),
                        item("Волна по треку · AudioMuse", TrackWave(true)),
                        item("Микс по исполнителю · AudioMuse", ArtistMix),
                    ]);
                    m.push(field(Field::Count, &a.mix_count.to_string()));
                    m.push(item(
                        &format!("Радиус сходства   {}", toggle(a.mix_radius)),
                        Radius,
                    ));
                    m.push(item(
                        &format!(
                            "Ограничить повторы исполнителя   {}",
                            toggle(a.mix_artist_limit)
                        ),
                        ArtistLimit,
                    ));
                    m.push(item(
                        &format!("Учитывать настроение   {}", toggle(a.mix_mood_filter)),
                        MoodFilter,
                    ));
                } else {
                    m.push(item("Подключить AudioMuse-AI…", Show(View::Muse)));
                }
                m
            }
            View::Muse => {
                let mut m = vec![
                    field(Field::MuseUrl, &a.muse_url),
                    field(Field::MuseServer, &a.muse_server),
                    item(
                        &format!(
                            "Авторизация   {}",
                            match a.auth_mode {
                                AuthMode::Login => "логин и пароль",
                                AuthMode::Token => "API-токен",
                                AuthMode::None => "без авторизации",
                            }
                        ),
                        Auth,
                    ),
                ];
                match a.auth_mode {
                    AuthMode::Login => m.extend([
                        field(Field::MuseUser, &a.muse_user),
                        field(Field::MusePassword, secret(&a.muse_password)),
                    ]),
                    AuthMode::Token => m.push(field(Field::MuseToken, secret(&a.muse_token))),
                    AuthMode::None => (),
                }
                m.push(item("Подключиться к AudioMuse-AI", ConnectMuse));
                m
            }
            View::Settings => {
                let mut m = vec![
                    item(
                        &format!("Обложки   {}", self.art.mode.name()),
                        Show(View::Protocols),
                    ),
                    item(
                        &format!(
                            "Палитра   {}",
                            ["Мята", "Лёд", "Сирень", "Янтарь"][a.palette]
                        ),
                        Palette,
                    ),
                ];
                if a.client.is_some() {
                    m.extend([
                        item(
                            if a.muse.is_some() {
                                "AudioMuse-AI   подключён"
                            } else {
                                "Подключить AudioMuse-AI…"
                            },
                            Show(View::Muse),
                        ),
                        item(
                            if a.prefetch_enabled {
                                "Предзагрузка   вкл"
                            } else {
                                "Предзагрузка   выкл"
                            },
                            Prefetch,
                        ),
                        field(Field::Quota, &a.cache_gib.to_string()),
                        item(
                            &format!(
                                "Размер кэша   {}",
                                a.cache_info
                                    .map(|s| format!(
                                        "{} треков · {} МиБ",
                                        s.audio_files,
                                        s.audio_bytes / 1_048_576
                                    ))
                                    .unwrap_or_else(|| "посчитать".into())
                            ),
                            CacheInfo,
                        ),
                        item("Очистить кэш…", ClearCache),
                        item(a.repeat.label(), Repeat),
                        item(&format!("ReplayGain   {:?}", a.replay_gain), Gain),
                        item(
                            &format!(
                                "Таймер сна   {}",
                                match a.sleep_timer {
                                    SleepTimer::Off => "выкл".into(),
                                    SleepTimer::EndOfTrack => "до конца трека".into(),
                                    SleepTimer::Deadline(t) => format!(
                                        "{} мин",
                                        t.saturating_duration_since(Instant::now())
                                            .as_secs()
                                            .div_ceil(60)
                                    ),
                                }
                            ),
                            Timer,
                        ),
                        item("Отключиться от Navidrome", Logout),
                    ]);
                } else {
                    m.push(item("Войти в Navidrome", Show(View::Login)));
                }
                if update::supported() {
                    m.push(item(
                        &format!("Автообновление   {}", toggle(self.auto_update)),
                        ToggleAutoUpdate,
                    ));
                    m.push(item(
                        &format!("Проверить обновления   ·   {}", self.update_status),
                        CheckUpdate,
                    ));
                }
                m.push(item("Справка по управлению", Show(View::Help)));
                m.push(item("Выход", Quit));
                m
            }
            View::ClearCache => vec![
                item("Отмена", Show(View::Settings)),
                item(
                    "Удалить загруженные треки, обложки и метаданные",
                    ClearCache,
                ),
            ],
            View::Actions => {
                let origin = self.history.last().map(|(v, _)| *v);
                let mut m = vec![];
                if matches!(origin, Some(View::Songs | View::Queue)) && self.seed.is_some() {
                    m.extend([
                        item("Добавить трек в конец очереди", AddQueue),
                        item("Волна по этому треку", TrackWave(false)),
                        item("Добавить в избранное", Star(true)),
                        item("Убрать из избранного", Star(false)),
                        item("Поставить оценку…", Edit(Field::Rating)),
                        item("Текст песни", Lyrics),
                    ]);
                }
                if origin == Some(View::Songs) {
                    m.push(item("Создать плейлист из подборки…", Edit(Field::Playlist)));
                    if a.open_playlist.is_some() {
                        m.push(item("Удалить трек из плейлиста", RemoveFromPlaylist));
                    }
                }
                if origin == Some(View::Playlists)
                    && self.seed.is_some()
                    && self
                        .history
                        .last()
                        .is_some_and(|(_, i)| *i < a.playlists.len())
                {
                    m.push(item(
                        "Добавить выбранный трек в этот плейлист",
                        AddToPlaylist,
                    ));
                }
                if origin == Some(View::Queue) {
                    m.extend([
                        item("Передвинуть выше", Move(-1)),
                        item("Передвинуть ниже", Move(1)),
                        item("Удалить из очереди", RemoveQueue),
                        item("Перемешать следующие треки", Shuffle),
                        item(a.repeat.label(), Repeat),
                        item("Сохранить очередь на сервере", SaveQueue),
                        item("Восстановить очередь с сервера", LoadQueue),
                    ]);
                }
                if origin == Some(View::Albums) && a.album_artist.is_none() {
                    if a.album_offset > 0 {
                        m.push(item(
                            "Предыдущие 50 альбомов",
                            Albums(a.album_offset.saturating_sub(50)),
                        ));
                    }
                    if a.albums.len() == 50 {
                        m.push(item("Следующие 50 альбомов", Albums(a.album_offset + 50)));
                    }
                }
                m
            }
            _ => vec![],
        }
    }

    pub(super) fn len(&self, a: &App) -> usize {
        match self.view {
            View::Songs => a.songs.len(),
            View::Queue => a.queue.len(),
            View::Albums => a.albums.len(),
            View::Artists => a.artists.len(),
            View::Playlists => a.playlists.len(),
            View::Genres => a.genres.len(),
            View::Moods => a.moods.values().map(Vec::len).sum(),
            View::Protocols => Mode::ALL.len(),
            View::Help => HELP.len(),
            View::Lyrics => a.lyrics.get(a.lyrics_index).map_or(0, |l| l.lines.len()),
            _ => self.menu(a).len(),
        }
    }
    pub(super) fn row(&self, i: usize, a: &App) -> String {
        let value = match self.view {
            View::Songs | View::Queue => {
                let songs = if self.view == View::Queue {
                    &a.queue
                } else {
                    &a.songs
                };
                let s = &songs[i];
                let marker = if self.view == View::Queue && a.queue_index == Some(i) {
                    "▶ "
                } else {
                    ""
                };
                format!(
                    "{marker}{}   ·   {}   {}",
                    s.title,
                    s.artist,
                    time(s.duration)
                )
            }
            View::Albums => {
                let v = &a.albums[i];
                format!("{}   ·   {}   ·   {} тр.", v.name, v.artist, v.song_count)
            }
            View::Artists => {
                let v = &a.artists[i];
                format!("{}   ·   {} альб.", v.name, v.album_count)
            }
            View::Playlists => {
                let v = &a.playlists[i];
                format!("{}   ·   {} тр.", v.name, v.song_count)
            }
            View::Genres => a.genres[i].clone(),
            View::Moods => {
                let (name, m) = mood(a, i).unwrap();
                format!(
                    "{}   ·   {}   ·   {} тр.",
                    name,
                    m.top_tags.join(", "),
                    m.n_songs
                )
            }
            View::Protocols => {
                let mode = Mode::ALL[i];
                let label = format!(
                    "{} {}",
                    if self.art.mode == mode { "●" } else { "○" },
                    mode.name()
                );
                match mode {
                    Mode::Auto => format!("{label}   определено: {:?}", self.art.detected),
                    Mode::Chafa => format!("{label}   цветные символы · нужна программа chafa"),
                    Mode::Blocks => format!("{label}   цветные полублоки Unicode"),
                    Mode::Off => format!("{label}   скрыть обложки"),
                    _ => label,
                }
            }
            View::Lyrics => a.lyrics[a.lyrics_index].lines[i].value.clone(),
            View::Help => HELP[i].into(),
            _ => self.menu(a).swap_remove(i).0,
        };
        clean(&value)
    }
    pub(super) fn actions(&mut self, app: &App) {
        if !matches!(
            self.view,
            View::Songs | View::Queue | View::Playlists | View::Albums
        ) {
            return;
        }
        if matches!(self.view, View::Songs | View::Queue) {
            self.seed = self.highlighted(app).cloned();
        }
        self.open(View::Actions);
        if self.len(app) == 0 {
            self.back(app);
        }
    }
    pub(super) fn context_key(&mut self, k: KeyCode, app: &mut App) {
        match k {
            KeyCode::Char('a') => self.actions(app),
            KeyCode::Char('l') if self.view == View::Lyrics && !app.lyrics.is_empty() => {
                app.lyrics_index = (app.lyrics_index + 1) % app.lyrics.len();
                self.cursor = 0;
            }
            _ => (),
        }
    }
    pub(super) fn submit(&mut self, a: &mut App) {
        let Some(Editor { field, value, .. }) = self.editor.take() else {
            return;
        };
        match field {
            Field::Server => a.server = value,
            Field::User => a.username = value,
            Field::Password => a.password = value,
            Field::MuseUrl => a.muse_url = value,
            Field::MuseServer => a.muse_server = value,
            Field::MuseUser => a.muse_user = value,
            Field::MusePassword => a.muse_password = value,
            Field::MuseToken => a.muse_token = value,
            Field::Search if !a.busy => {
                self.query = value;
                self.tab = 0;
                self.root(View::Library);
                self.open(View::Songs);
                a.songs.clear();
                a.load_songs(Some(self.query.clone()));
            }
            Field::Playlist if !a.busy && !value.trim().is_empty() => {
                let songs = a.songs.clone();
                self.back(a);
                self.fetch(a, move |c| {
                    Message::Created(c.create_playlist(&value, &songs))
                });
            }
            Field::Artist if !a.busy => {
                if let Some(m) = a.muse.clone() {
                    let count = a.mix_count;
                    let t = a.temperature;
                    a.songs.clear();
                    a.open_playlist = None;
                    self.open(View::Songs);
                    a.spawn(move || Message::Songs(m.artist_mix(&value, count, t)));
                }
            }
            Field::Rating if !a.busy => {
                if let (Ok(r @ 0..=5), Some(song)) =
                    (value.trim().parse::<u8>(), self.seed.as_ref())
                {
                    let id = song.id.clone();
                    self.back(a);
                    self.fetch(a, move |c| {
                        let res = c.rate_song(&id, r);
                        Message::Rated(id, r, res)
                    });
                } else {
                    a.status = "Введите число от 0 до 5".into();
                }
            }
            Field::Count => {
                if let Ok(n @ 1..=100) = value.trim().parse::<usize>() {
                    a.mix_count = n;
                } else {
                    a.status = "Введите число от 1 до 100".into();
                }
            }
            Field::Quota if !a.busy => {
                if let Ok(n @ 1..=20) = value.trim().parse::<u8>() {
                    a.cache_gib = n;
                    self.fetch(a, move |c| {
                        Message::CacheChanged(c.set_audio_cache_limit(u64::from(n) << 30))
                    });
                } else {
                    a.status = "Введите число от 1 до 20".into();
                }
            }
            _ => (),
        }
        if self.view == View::Login {
            self.move_cursor(1, a);
        }
    }
    pub(super) fn activate(&mut self, a: &mut App) {
        let i = self.cursor;
        if i >= self.len(a) {
            return;
        }
        if a.busy
            && !matches!(
                self.view,
                View::Help | View::Protocols | View::Queue | View::Settings
            )
        {
            return;
        }
        match self.view {
            View::Songs | View::Queue => {
                self.seed = self.highlighted(a).cloned();
                if self.view == View::Songs {
                    a.end_wave();
                    a.queue = a.songs.clone();
                    a.resume_position = None;
                }
                a.play_index(i);
            }
            View::Albums => {
                let id = a.albums[i].id.clone();
                a.open_playlist = None;
                a.songs.clear();
                self.open(View::Songs);
                self.fetch(a, move |c| Message::Songs(c.album_songs(&id)));
            }
            View::Artists => {
                let id = a.artists[i].id.clone();
                a.albums.clear();
                self.open(View::Albums);
                self.fetch(a, move |c| {
                    let res = c.artist_albums(&id);
                    Message::Albums(0, Some(id), res)
                });
            }
            View::Playlists => {
                let id = a.playlists[i].id.clone();
                a.songs.clear();
                a.open_playlist = None;
                self.open(View::Songs);
                self.fetch(a, move |c| {
                    let r = c.playlist(&id);
                    Message::PlaylistLoaded(id, r)
                });
            }
            View::Genres => self.wave(a, WaveSource::Genre(a.genres[i].clone())),
            View::Moods => {
                let (name, m) = mood(a, i).unwrap();
                let src = WaveSource::Mood(name.to_string(), m.index, similar(a));
                self.wave(a, src);
            }
            View::Protocols => {
                self.art.mode = Mode::ALL[i];
                self.saved_mode = Some(self.art.mode);
                a.status = format!("Обложки · {}", self.art.mode.name());
            }
            View::Lyrics => {
                if self
                    .seed
                    .as_ref()
                    .zip(a.queue_index.and_then(|i| a.queue.get(i)))
                    .is_some_and(|(x, y)| x.id == y.id)
                {
                    if let Some(pos) = a.lyrics[a.lyrics_index].seek_position(i) {
                        self.seek(a, pos);
                    }
                }
            }
            View::Help => (),
            _ => self.command(self.menu(a)[i].1, a),
        }
    }
    fn wave(&mut self, a: &mut App, src: WaveSource) {
        a.start_wave(src);
        self.tab = 2;
        self.root(View::Queue);
    }
    fn command(&mut self, cmd: Action, a: &mut App) {
        use Action::*;
        match cmd {
            ToggleAutoUpdate => {
                self.auto_update = !self.auto_update;
                if self.auto_update {
                    self.start_update();
                }
            }
            CheckUpdate => {
                self.start_update();
                a.status.clone_from(&self.update_status);
            }
            Edit(f) => {
                let value = match f {
                    Field::Server => &a.server,
                    Field::User => &a.username,
                    Field::Password => &a.password,
                    Field::MuseUrl => &a.muse_url,
                    Field::MuseServer => &a.muse_server,
                    Field::MuseUser => &a.muse_user,
                    Field::MusePassword => &a.muse_password,
                    Field::MuseToken => &a.muse_token,
                    Field::Search => &self.query,
                    _ => "",
                };
                let value = match f {
                    Field::Quota => a.cache_gib.to_string(),
                    Field::Count => a.mix_count.to_string(),
                    Field::Rating => self
                        .seed
                        .as_ref()
                        .and_then(|s| s.user_rating)
                        .unwrap_or(0)
                        .to_string(),
                    _ => value.to_owned(),
                };
                self.edit(f, value);
            }
            Connect if !a.busy => a.connect(),
            ConnectMuse if !a.busy => {
                let url = a.muse_url.clone();
                let server = a.muse_server.clone();
                let auth = match a.auth_mode {
                    AuthMode::Login => Authentication::Login {
                        username: a.muse_user.clone(),
                        password: a.muse_password.clone(),
                    },
                    AuthMode::Token => Authentication::Token(a.muse_token.clone()),
                    AuthMode::None => Authentication::None,
                };
                a.spawn(move || Message::MuseConnected(AudioMuse::connect(&url, auth, &server)));
            }
            Auth => {
                a.auth_mode = match a.auth_mode {
                    AuthMode::Login => AuthMode::Token,
                    AuthMode::Token => AuthMode::None,
                    AuthMode::None => AuthMode::Login,
                }
            }
            Songs => self.open(View::Songs),
            Random => {
                a.songs.clear();
                self.open(View::Songs);
                a.load_songs(None);
            }
            Favorites | FavoriteMix => {
                a.songs.clear();
                a.open_playlist = None;
                self.open(View::Songs);
                let n = a.mix_count;
                self.fetch(a, move |c| {
                    Message::Songs(if matches!(cmd, Favorites) {
                        c.favorite_songs()
                    } else {
                        c.favorite_wave(n)
                    })
                });
            }
            Albums(offset) => {
                if self.view == View::Actions {
                    self.back(a);
                }
                a.albums.clear();
                self.open(View::Albums);
                self.cursor = 0;
                self.fetch(a, move |c| {
                    Message::Albums(offset, None, c.albums(offset, 50))
                });
            }
            Artists => {
                self.open(View::Artists);
                self.fetch(a, |c| Message::Artists(c.artists()));
            }
            Show(View::Muse) => {
                if a.muse_user.is_empty() {
                    a.muse_user = a.username.clone();
                }
                self.open(View::Muse);
            }
            Show(View::Settings) if self.view == View::ClearCache => self.back(a),
            Show(v) => self.open(v),
            GenreList => {
                self.open(View::Genres);
                self.fetch(a, |c| Message::Genres(c.genres()));
            }
            MoodList => self.open(View::Moods),
            ArtistMix => self.edit(
                Field::Artist,
                self.seed
                    .as_ref()
                    .map(|s| s.artist.clone())
                    .unwrap_or_default(),
            ),
            TrackWave(muse) => {
                if let Some(s) = self.seed.as_ref().or(a.selected.as_ref()) {
                    let id = s.id.clone();
                    let source = if muse {
                        WaveSource::Track(id, similar(a))
                    } else {
                        WaveSource::Navidrome(id)
                    };
                    self.wave(a, source);
                } else {
                    a.status = "Сначала выберите трек в медиатеке".into();
                }
            }
            AddQueue => {
                if let Some(s) = self.seed.clone() {
                    a.queue.push(s);
                    a.schedule_prefetch();
                    a.status = "Трек добавлен в очередь".into();
                }
                self.back(a);
            }
            Star(on) => {
                if let Some(s) = self.seed.clone() {
                    self.fetch(a, move |c| {
                        Message::FavoriteUpdated(c.set_favorite(&s.id, on), on)
                    });
                }
                self.back(a);
            }
            Lyrics => {
                if let Some(s) = self.seed.clone() {
                    let id = s.id.clone();
                    a.select(s);
                    a.lyrics.clear();
                    a.lyrics_song = None;
                    let rev = a.session_revision;
                    self.open(View::Lyrics);
                    self.fetch(a, move |c| {
                        let r = c.lyrics(&id);
                        Message::Lyrics(rev, id, r)
                    });
                }
            }
            Palette => a.palette = (a.palette + 1) % 4,
            Prefetch => {
                a.prefetch_enabled = !a.prefetch_enabled;
                a.schedule_prefetch();
            }
            Repeat => {
                a.repeat = a.repeat.next();
                a.schedule_prefetch();
            }
            Gain => {
                use player::ReplayGain::*;
                a.replay_gain = match a.replay_gain {
                    Off => Track,
                    Track => Album,
                    Album => Off,
                };
            }
            Timer => {
                a.sleep_timer = match a.sleep_timer {
                    SleepTimer::Off => {
                        SleepTimer::after(Instant::now(), Duration::from_secs(30 * 60))
                    }
                    SleepTimer::Deadline(_) => SleepTimer::EndOfTrack,
                    SleepTimer::EndOfTrack => SleepTimer::Off,
                }
            }
            ClearCache if a.busy || a.player.is_some() || a.loading_audio => {
                a.status =
                    "Чтобы очистить кэш, остановите плеер и дождитесь завершения загрузки".into()
            }
            ClearCache if self.view != View::ClearCache => self.open(View::ClearCache),
            ClearCache => {
                a.prefetcher.clear();
                self.fetch(a, |c| Message::CacheChanged(c.clear_cache()));
                self.back(a);
            }
            Radius => a.mix_radius = !a.mix_radius,
            ArtistLimit => a.mix_artist_limit = !a.mix_artist_limit,
            MoodFilter => a.mix_mood_filter = !a.mix_mood_filter,
            CacheInfo => self.fetch(a, |c| Message::CacheInfo(c.cache_stats())),
            SaveQueue => {
                let songs = a.queue.clone();
                let id = a
                    .queue_index
                    .and_then(|i| songs.get(i))
                    .map(|s| s.id.clone());
                let pos = a.resume_position.map_or(a.position, |(_, p)| p);
                self.fetch(a, move |c| {
                    Message::QueueSaved(c.save_queue(&songs, id.as_deref(), (pos * 1000.0) as u64))
                });
                self.back(a);
            }
            LoadQueue => {
                self.fetch(a, |c| Message::QueueLoaded(c.saved_queue()));
                self.back(a);
            }
            Move(_) | RemoveQueue | Shuffle if a.loading_audio => {
                a.status = "Дождитесь загрузки текущего трека".into()
            }
            Move(delta) => {
                self.back(a);
                if queue::move_by(&mut a.queue, &mut a.queue_index, self.cursor, delta) {
                    self.move_cursor(delta, a);
                    sync_queue(a);
                }
            }
            RemoveQueue => {
                self.back(a);
                if queue::remove(&mut a.queue, &mut a.queue_index, self.cursor) {
                    sync_queue(a);
                } else {
                    a.status = "Текущая композиция остаётся в очереди".into();
                }
            }
            Shuffle => {
                if let Some(i) = a.queue_index {
                    queue::shuffle_upcoming(&mut a.queue, i, &mut rand::thread_rng());
                } else {
                    use rand::seq::SliceRandom;
                    a.queue.shuffle(&mut rand::thread_rng());
                }
                sync_queue(a);
                self.back(a);
            }
            RemoveFromPlaylist => {
                self.back(a);
                if let Some(id) = a.open_playlist.clone() {
                    let i = self.cursor;
                    self.fetch(a, move |c| {
                        Message::PlaylistUpdated(
                            c.remove_from_playlist(&id, i).and_then(|_| c.playlist(&id)),
                        )
                    });
                }
            }
            AddToPlaylist => {
                self.back(a);
                if let (Some(p), Some(s)) = (a.playlists.get(self.cursor), self.seed.as_ref()) {
                    let (id, track) = (p.id.clone(), s.id.clone());
                    self.open(View::Songs);
                    a.songs.clear();
                    a.open_playlist = None;
                    self.fetch(a, move |c| {
                        let r = c.add_to_playlist(&id, &track).and_then(|_| c.playlist(&id));
                        Message::PlaylistLoaded(id, r)
                    });
                }
            }
            Logout if !a.busy => {
                a.disconnect();
                self.seed = None;
                self.query.clear();
                self.tab = 0;
                self.root(View::Login);
            }
            Quit => self.quit = true,
            _ => (),
        }
    }
}

fn similar(a: &App) -> SimilarOptions {
    SimilarOptions {
        count: a.mix_count,
        artist_limit: a.mix_artist_limit,
        radius: a.mix_radius,
        mood_similarity: a.mix_mood_filter,
    }
}
fn mood(a: &App, index: usize) -> Option<(&str, &Mood)> {
    a.moods
        .iter()
        .flat_map(|(name, ms)| ms.iter().map(move |m| (name.as_str(), m)))
        .nth(index)
}
fn sync_queue(a: &mut App) {
    if let (Some(index), Some((_, pos))) = (a.queue_index, a.resume_position) {
        a.resume_position = Some((index, pos));
    }
    a.schedule_prefetch();
}

fn toggle(value: bool) -> &'static str {
    if value {
        "вкл"
    } else {
        "выкл"
    }
}
