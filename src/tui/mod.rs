mod art;
mod browse;
mod draw;
mod wired;
use super::*;
use art::{Artwork, Mode};
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
};
use ratatui::{
    layout::{Position, Rect},
    prelude::{Color, Frame, Style, Text},
    widgets::{Paragraph, Wrap},
};
use ratatui_image::picker::Picker;
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};
use unicode_width::UnicodeWidthStr;

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Config {
    auto_update: bool,
    mode: Mode,
    player: Option<Preferences>,
    login: Option<LoginHint>,
    wired_layer: wired::Layer,
    dial: wired::Dial,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct LoginHint {
    server: String,
    username: String,
}
fn config_path() -> io::Result<PathBuf> {
    directories::ProjectDirs::from("org", "clify", "clify")
        .map(|p| p.config_dir().join("terminal.json"))
        .ok_or_else(|| io::Error::other("Каталог настроек недоступен"))
}
impl Config {
    fn load() -> io::Result<Self> {
        match std::fs::read(config_path()?) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    fn save(&self) -> io::Result<()> {
        let path = config_path()?;
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.persist(path)?;
        Ok(())
    }
}

struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            DisableMouseCapture,
            crossterm::cursor::Show
        );
        let _ = ratatui::try_restore();
    }
}

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    const USAGE:&str="CLIFY · терминальный клиент Navidrome\n\nclify [--cover auto|kitty|iterm2|sixel|chafa|blocks|off]\nclify --update  · установить текущий релиз\nclify --version\nclify --gui  (сборка с --features desktop)\n\nTab — разделы, ↑↓ — выбор, Enter — открыть, F2 — подробности статуса, v — WIRED, ? — справка, q — выход.";
    let override_mode = match args {
        [] => None,
        [arg] if matches!(arg.as_str(), "-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        [opt, mode] if opt == "--cover" => {
            Some(Mode::parse(mode).ok_or("Неизвестный режим обложек. См. --help")?)
        }
        _ => return Err(USAGE.into()),
    };
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Для CLIFY нужен интерактивный терминал. См. --help".into());
    }
    let config = Config::load()?;
    let mode = override_mode.unwrap_or(config.mode);
    let mut app = App::new(config.player);
    let mut login = config.login;
    if let Some(hint) = &login {
        app.server = hint.server.clone();
        app.username = hint.username.clone();
    }
    let _guard = TerminalGuard;
    let mut term = ratatui::try_init()?;
    // Probe before crossterm begins consuming keyboard and mouse events.
    let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
    execute!(io::stdout(), EnableMouseCapture, EnableBracketedPaste)?;
    let mut ui = Screen::new(picker, mode);
    ui.auto_update = config.auto_update && update::supported();
    ui.wired.layer = config.wired_layer;
    ui.wired.dial = config.dial;
    if login.is_some() {
        ui.cursor = 2;
    }
    while !ui.quit {
        let connected = app.client.is_some();
        app.poll();
        ui.poll_update(&mut app);
        if !connected && app.client.is_some() {
            login = Some(LoginHint {
                server: app.server.clone(),
                username: app.username.clone(),
            });
        }
        if ui.view == View::Login && app.client.is_some() {
            ui.root(View::Songs);
        }
        term.draw(|f| ui.draw(f, &app))?;
        if event::poll(Duration::from_millis(if ui.view == View::Wired {
            50
        } else {
            100
        }))? {
            ui.event(event::read()?, &mut app);
        }
    }
    let mode = ui.saved_mode.unwrap_or(config.mode);
    Config {
        auto_update: ui.auto_update,
        mode,
        player: Some(app.preferences()),
        wired_layer: ui.wired.layer,
        dial: ui.wired.dial,
        login,
    }
    .save()?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Login,
    Library,
    Songs,
    Albums,
    Artists,
    Playlists,
    Queue,
    Wave,
    Genres,
    Moods,
    Settings,
    Muse,
    ClearCache,
    Protocols,
    Lyrics,
    Help,
    Wired,
    Actions,
}
const TABS: [(View, &str); 5] = [
    (View::Library, "Медиатека"),
    (View::Playlists, "Плейлисты"),
    (View::Queue, "Очередь"),
    (View::Wave, "Волна"),
    (View::Settings, "Настройки"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Server,
    User,
    Password,
    Search,
    Playlist,
    MuseUrl,
    MuseServer,
    MuseUser,
    MusePassword,
    MuseToken,
    Artist,
    Rating,
    Count,
    Quota,
}
impl Field {
    fn secret(self) -> bool {
        matches!(self, Self::Password | Self::MuseToken | Self::MusePassword)
    }
    fn label(self) -> &'static str {
        match self {
            Self::Server => "Адрес Navidrome",
            Self::User => "Логин",
            Self::Password => "Пароль",
            Self::Search => "Поиск треков",
            Self::Playlist => "Название нового плейлиста",
            Self::MuseUrl => "Адрес AudioMuse-AI",
            Self::MuseServer => "Имя медиасервера (необязательно)",
            Self::MuseUser => "Логин AudioMuse-AI",
            Self::MusePassword => "Пароль AudioMuse-AI",
            Self::MuseToken => "API-токен",
            Self::Artist => "Имя исполнителя",
            Self::Rating => "Оценка от 0 до 5",
            Self::Count => "Число треков в подборке (1–100)",
            Self::Quota => "Лимит аудиокэша от 1 до 20 ГиБ",
        }
    }
}
struct Editor {
    field: Field,
    value: String,
    cursor: usize,
}
impl Editor {
    fn new(field: Field, value: String) -> Self {
        let cursor = value.len();
        Self {
            field,
            value,
            cursor,
        }
    }
    fn insert(&mut self, s: &str) {
        let s = clean(s);
        self.value.insert_str(self.cursor, &s);
        self.cursor += s.len();
    }
    fn prev(&self) -> usize {
        self.value[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.value[self.cursor..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0)
    }
    fn display(&self, s: &str) -> String {
        if self.field.secret() {
            "•".repeat(s.chars().count())
        } else {
            s.into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Status,
    Tab(usize),
    Row(usize),
    Back,
    Help,
    Actions,
    Quit,
    Play,
    Previous,
    Next,
    Stop,
    Vol(i8),
    Search,
    Confirm,
    Cancel,
    Seek(u16, u16),
    OpenWired,
    Wired(wired::Command),
}
struct Screen {
    auto_update: bool,
    last_update_check: Option<Instant>,
    update_task: Option<std::thread::JoinHandle<Result<(String, bool), String>>>,
    restart_for_update: bool,
    update_status: String,
    view: View,
    tab: usize,
    history: Vec<(View, usize)>,
    cursor: usize,
    offset: usize,
    visible: usize,
    hits: Vec<(Rect, Hit)>,
    list_rect: Rect,
    last_click: Option<(View, usize, Instant)>,
    editor: Option<Editor>,
    status_details: Option<String>,
    status_scroll: u16,
    status_max_scroll: u16,
    small: bool,
    art: Artwork,
    wired: wired::Wired,
    saved_mode: Option<Mode>,
    quit: bool,
    seed: Option<Song>,
    query: String,
}
impl Screen {
    fn new(picker: Picker, mode: Mode) -> Self {
        Self {
            auto_update: false,
            last_update_check: None,
            update_task: None,
            restart_for_update: false,
            update_status: format!("CLIFY {}", update::VERSION),
            view: View::Login,
            tab: 0,
            history: vec![],
            cursor: 0,
            offset: 0,
            visible: 1,
            hits: vec![],
            list_rect: Rect::default(),
            last_click: None,
            editor: None,
            status_details: None,
            status_scroll: 0,
            status_max_scroll: 0,
            small: false,
            wired: wired::Wired::default(),
            art: Artwork::new(picker, mode),
            saved_mode: None,
            quit: false,
            seed: None,
            query: String::new(),
        }
    }
    fn start_update(&mut self) {
        if self.update_task.is_none() && !self.restart_for_update {
            self.last_update_check = Some(Instant::now());
            self.update_status = "Проверка GitHub Releases…".into();
            self.update_task = Some(std::thread::spawn(update::run));
        }
    }
    fn poll_update(&mut self, app: &mut App) {
        if self
            .update_task
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            let result = self
                .update_task
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Не удалось завершить проверку обновлений".into()));
            let (message, installed) = result.unwrap_or_else(|e| (e, false));
            self.restart_for_update = installed;
            self.update_status = message;
            if installed || self.view == View::Settings {
                app.status.clone_from(&self.update_status);
            }
        }
        if self.auto_update
            && self
                .last_update_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(24 * 3600))
        {
            self.start_update();
        }
    }
    fn set_view(&mut self, v: View, cursor: usize) {
        if self.view == View::Wired && v != View::Wired {
            self.wired.leave();
        }
        self.view = v;
        self.cursor = cursor;
        self.offset = 0;
        self.last_click = None;
    }
    fn root(&mut self, v: View) {
        self.history.clear();
        self.set_view(v, 0);
    }
    fn open(&mut self, v: View) {
        if self.view != v {
            self.history.push((self.view, self.cursor));
            self.set_view(v, 0);
        }
    }
    fn back(&mut self, app: &App) {
        if let Some((v, i)) = self.history.pop() {
            self.set_view(v, i);
        } else if app.client.is_some() {
            self.tab = 0;
            self.root(View::Library);
        }
    }
    fn next_tab(&mut self, step: usize, app: &mut App) {
        let i = if app.client.is_none() {
            if self.view == View::Login {
                4
            } else {
                0
            }
        } else {
            (self.tab + step) % TABS.len()
        };
        self.go_tab(i, app);
    }
    fn go_tab(&mut self, i: usize, app: &mut App) {
        if let Some(s) = self.highlighted(app) {
            self.seed = Some(s.clone());
        }
        if app.client.is_none() && i != 4 {
            self.tab = 0;
            self.root(View::Login);
            return;
        }
        if i == 1 && app.busy {
            return;
        }
        self.tab = i;
        self.root(TABS[i].0);
        if self.view == View::Playlists {
            self.fetch(app, |c| Message::Playlists(c.playlists()));
        }
    }
    fn fetch(&self, app: &mut App, work: impl FnOnce(Client) -> Message + Send + 'static) {
        if !app.busy {
            if let Some(c) = app.client.clone() {
                app.spawn(move || work(c));
            }
        }
    }
    fn move_cursor(&mut self, n: isize, app: &App) {
        if self.view == View::Wired {
            if self.wired.layer == wired::Layer::Map {
                self.wired.move_by(app, n);
            }
            return;
        }
        self.cursor = self
            .cursor
            .saturating_add_signed(n)
            .min(self.len(app).saturating_sub(1));
    }
    fn highlighted<'a>(&self, app: &'a App) -> Option<&'a Song> {
        match self.view {
            View::Songs => app.songs.get(self.cursor),
            View::Queue => app.queue.get(self.cursor),
            _ => None,
        }
    }
    fn transport(&mut self, app: &mut App, action: Hit) {
        let mpv = app.player.as_ref().is_some_and(|p| p.is_mpv);
        match action {
            Hit::Play if mpv => {
                let pause = !app.paused;
                app.player_command(
                    PlayerAction::Pause(pause),
                    serde_json::json!(["set_property", "pause", pause]),
                );
            }
            Hit::Play if app.player.is_some() => app.status = "Для паузы нужен mpv".into(),
            Hit::Play if !app.loading_audio => {
                if let Some(i) = app.queue_index {
                    app.play_index(i);
                } else if self.highlighted(app).is_some() {
                    self.activate(app);
                } else if let Some(s) = self.seed.clone() {
                    app.selected = Some(s);
                    app.play();
                }
            }
            Hit::Previous => app.step(-1),
            Hit::Next => app.step(1),
            Hit::Stop => {
                app.end_wave();
                app.prefetcher.clear();
                app.resume_position = None;
                app.stop();
                app.status = "Остановлено".into();
            }
            Hit::Vol(delta) => {
                app.volume = app.volume.saturating_add_signed(delta).min(100);
                if mpv {
                    app.player_command(
                        PlayerAction::Volume,
                        serde_json::json!(["set_property", "volume", app.volume]),
                    );
                }
            }
            Hit::Seek(x, w) if mpv && w > 1 => {
                self.seek(app, app.duration * f64::from(x) / f64::from(w - 1))
            }
            _ => (),
        }
    }
    fn seek(&self, app: &mut App, pos: f64) {
        if app.player.as_ref().is_some_and(|p| p.is_mpv) {
            app.last_listened_position = None;
            app.player_command(
                PlayerAction::Seek,
                serde_json::json!([
                    "seek",
                    pos.clamp(0.0, app.duration.max(0.0)),
                    "absolute+exact"
                ]),
            );
        }
    }
    fn event(&mut self, event: Event, app: &mut App) {
        match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(k, app),
            Event::Paste(text) => {
                if let Some(ed) = &mut self.editor {
                    ed.insert(&text);
                }
            }
            Event::Mouse(m) => {
                let pos = Position::new(m.column, m.row);
                match m.kind {
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                        if self.editor.is_none() && self.list_rect.contains(pos) =>
                    {
                        let step = if m.kind == MouseEventKind::ScrollUp {
                            -3
                        } else {
                            3
                        };
                        if self.status_details.is_some() {
                            self.scroll_details(step);
                        } else {
                            self.move_cursor(step.into(), app);
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left) => {
                        if let Some((rect, hit)) = self
                            .hits
                            .iter()
                            .rev()
                            .find(|(r, _)| r.contains(pos))
                            .copied()
                        {
                            match hit {
                                Hit::Status => self.toggle_details(app),
                                Hit::OpenWired => self.open_wired(app),
                                Hit::Wired(wired::Command::Scale) => {
                                    self.wired.dial.click(m.column - rect.x, rect.width)
                                }
                                Hit::Wired(cmd) => self.wired_command(cmd, app),
                                Hit::Confirm => self.submit(app),
                                Hit::Cancel => self.editor = None,
                                Hit::Row(i) => {
                                    let double = self.last_click.is_some_and(|(v, n, t)| {
                                        v == self.view
                                            && n == i
                                            && t.elapsed() < Duration::from_millis(450)
                                    });
                                    self.cursor = i;
                                    self.last_click = Some((self.view, i, Instant::now()));
                                    if self.highlighted(app).is_none() || double {
                                        self.activate(app);
                                    } else {
                                        self.seed = self.highlighted(app).cloned();
                                    }
                                }
                                Hit::Actions => self.actions(app),
                                Hit::Tab(i) => self.go_tab(i, app),
                                Hit::Back => self.back(app),
                                Hit::Help => self.help(),
                                Hit::Quit => self.quit = true,
                                Hit::Search => self.edit(Field::Search, self.query.clone()),
                                Hit::Seek(..) => {
                                    self.transport(app, Hit::Seek(m.column - rect.x, rect.width))
                                }
                                a => self.transport(app, a),
                            }
                        }
                    }
                    _ => (),
                }
            }
            _ => (),
        }
    }
    fn help(&mut self) {
        self.open(View::Help);
    }
    fn toggle_details(&mut self, app: &App) {
        if self.status_details.take().is_none() {
            self.status_details = Some(clean(&app.status));
            self.status_scroll = 0;
        }
    }
    fn scroll_details(&mut self, step: i16) {
        self.status_scroll = self
            .status_scroll
            .saturating_add_signed(step)
            .min(self.status_max_scroll);
    }
    fn edit(&mut self, f: Field, s: String) {
        self.editor = Some(Editor::new(f, s));
    }
    fn key(&mut self, k: KeyEvent, app: &mut App) {
        use KeyCode::*;
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == Char('c') {
            self.quit = true;
            return;
        }
        if self.small {
            if k.code == Char('q') {
                self.quit = true;
            }
            return;
        }
        if let Some(ed) = &mut self.editor {
            match k.code {
                Esc => self.editor = None,
                Enter => self.submit(app),
                Left => ed.cursor = ed.prev(),
                Right => ed.cursor = ed.next(),
                Home => ed.cursor = 0,
                End => ed.cursor = ed.value.len(),
                Backspace => {
                    let prev = ed.prev();
                    ed.value.drain(prev..ed.cursor);
                    ed.cursor = prev;
                }
                Delete => {
                    ed.value.drain(ed.cursor..ed.next());
                }
                Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    ed.value.clear();
                    ed.cursor = 0;
                }
                Char(c)
                    if !k
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    ed.insert(&c.to_string())
                }
                _ => (),
            }
            return;
        }
        if self.status_details.is_some() {
            let page = self.list_rect.height as i16;
            match k.code {
                Esc | Enter | F(2) => self.toggle_details(app),
                Up | Char('k') => self.scroll_details(-1),
                Down | Char('j') => self.scroll_details(1),
                PageUp => self.scroll_details(-page),
                PageDown => self.scroll_details(page),
                Home => self.status_scroll = 0,
                End => self.status_scroll = self.status_max_scroll,
                _ => (),
            }
            return;
        }
        if self.view == View::Wired && self.wired.layer == wired::Layer::Dial {
            let cmd = match k.code {
                Char('[') | Left => Some(wired::Command::StepDial(-1)),
                Char(']') | Right => Some(wired::Command::StepDial(1)),
                Enter => Some(wired::Command::Decode),
                _ => None,
            };
            if let Some(cmd) = cmd {
                self.wired_command(cmd, app);
                return;
            }
        }
        match k.code {
            F(2) => self.toggle_details(app),
            Char('v') => self.open_wired(app),
            Char('m') if self.view == View::Wired => self.wired_command(wired::Command::Cycle, app),
            Char('h') if self.view == View::Wired && self.wired.layer != wired::Layer::Dial => {
                self.wired_command(wired::Command::Hold, app)
            }
            Enter if self.view == View::Wired && self.wired.layer == wired::Layer::Map => {
                self.wired_command(wired::Command::Tune, app)
            }
            Char('q') => self.quit = true,
            Char('?') | F(1) if self.view == View::Help => self.back(app),
            Char('?') | F(1) => self.help(),
            Esc | Backspace => self.back(app),
            Tab => self.next_tab(1, app),
            BackTab => self.next_tab(TABS.len() - 1, app),
            Char('1'..='5') => {
                if let Char(c) = k.code {
                    self.go_tab((c as u8 - b'1') as usize, app);
                }
            }
            Up | Char('k') => self.move_cursor(-1, app),
            Down | Char('j') => self.move_cursor(1, app),
            PageUp => self.move_cursor(-(self.visible as isize), app),
            PageDown => self.move_cursor(self.visible as isize, app),
            Home => self.cursor = 0,
            End => self.cursor = self.len(app).saturating_sub(1),
            Enter => self.activate(app),
            Char('/') if app.client.is_some() && !app.busy => {
                self.edit(Field::Search, self.query.clone())
            }
            Char(' ') => self.transport(app, Hit::Play),
            Char('n') => self.transport(app, Hit::Next),
            Char('p') => self.transport(app, Hit::Previous),
            Char('x') => self.transport(app, Hit::Stop),
            Char('+' | '=') => self.transport(app, Hit::Vol(5)),
            Char('-') => self.transport(app, Hit::Vol(-5)),
            Left => self.seek(app, app.position - 5.0),
            Right => self.seek(app, app.position + 5.0),
            code => self.context_key(code, app),
        }
    }
}
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
fn time(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::MouseEvent;
    use ratatui::backend::TestBackend;

    fn draw(ui: &mut Screen, a: &App, w: u16, h: u16) -> String {
        let mut terminal = ratatui::Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui.draw(f, a)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    fn press(ui: &mut Screen, app: &mut App, code: KeyCode) {
        ui.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), app);
    }
    fn click(ui: &mut Screen, app: &mut App, pos: Position) {
        ui.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: pos.x,
                row: pos.y,
                modifiers: KeyModifiers::NONE,
            }),
            app,
        );
    }

    #[test]
    fn status_details_wrap_scroll_and_close_without_changing_login_selection() {
        let mut a = App::new(None);
        a.status = format!("{} cause-at-end", "network detail ".repeat(80));
        let mut ui = Screen::new(Picker::halfblocks(), Mode::Off);
        ui.cursor = 3;
        draw(&mut ui, &a, 36, 12);
        click(&mut ui, &mut a, Position::new(1, 11));
        assert!(draw(&mut ui, &a, 36, 12).contains("Подробности статуса"));
        a.status = "Другой статус".into();
        press(&mut ui, &mut a, KeyCode::End);
        assert!(draw(&mut ui, &a, 36, 12).contains("cause-at-end"));
        press(&mut ui, &mut a, KeyCode::Esc);
        assert!(ui.status_details.is_none());
        assert_eq!(ui.cursor, 3);
        press(&mut ui, &mut a, KeyCode::F(2));
        assert!(draw(&mut ui, &a, 36, 12).contains("Другой статус"));
    }

    #[test]
    fn mouse_keyboard_and_scrolled_hitboxes_reach_the_same_song() {
        let mut a = App::new(None);
        a.songs = (0..60)
            .map(|i| Song {
                id: i.to_string(),
                title: format!("Трек {i}"),
                ..Default::default()
            })
            .collect();
        let mut ui = Screen::new(Picker::halfblocks(), Mode::Off);
        ui.root(View::Songs);
        draw(&mut ui, &a, 80, 18);
        press(&mut ui, &mut a, KeyCode::End);
        draw(&mut ui, &a, 80, 18);
        let target = ui.offset + 1;
        click(&mut ui, &mut a, Position::new(3, 5));
        assert_eq!(ui.cursor, target);
        assert!(ui.seed.as_ref().is_some_and(|s| s.id == target.to_string()));
        press(&mut ui, &mut a, KeyCode::Char('a'));
        press(&mut ui, &mut a, KeyCode::Enter);
        assert_eq!(a.queue[0].id, target.to_string());
        assert_eq!(ui.view, View::Songs);
    }

    #[test]
    fn password_editor_masks_unicode_and_captures_global_shortcuts() {
        let mut a = App::new(None);
        let mut ui = Screen::new(Picker::halfblocks(), Mode::Off);
        ui.edit(Field::Password, String::new());
        ui.event(Event::Paste("пароль界".into()), &mut a);
        press(&mut ui, &mut a, KeyCode::Left);
        press(&mut ui, &mut a, KeyCode::Backspace);
        press(&mut ui, &mut a, KeyCode::Char('q'));
        let display = draw(&mut ui, &a, 46, 16);
        assert!(!display.contains("парол"));
        assert!(display.contains("••••"));
        assert!(!ui.quit);
        press(&mut ui, &mut a, KeyCode::Enter);
        assert_eq!(a.password, "паролq界");
        assert!(!serde_json::to_string(&a.preferences())
            .unwrap()
            .contains("парол"));
        press(&mut ui, &mut a, KeyCode::Tab);
        assert_eq!(ui.view, View::Settings);
        press(&mut ui, &mut a, KeyCode::Enter);
        assert_eq!(ui.view, View::Protocols);
        for size in [(31, 10), (32, 11), (80, 24)] {
            draw(&mut ui, &a, size.0, size.1);
        }
    }
}
