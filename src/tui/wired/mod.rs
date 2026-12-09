//! WIRED is a local receiver desk. Its route follows the order of the displayed songs.
mod dial;
mod signal;
use super::{
    clean, App, Color, Duration, Frame, Hit, Instant, Paragraph, Rect, Screen, Song, Style, View,
};
pub(in crate::tui) use dial::Dial;
use ratatui::layout::{Constraint, Layout};
use signal::{Analyzer, Sample, Signal, BANDS, FPS};
use std::collections::VecDeque;

const CALLSIGNS: [&str; 6] = [
    "SUBSTATION",
    "ROOFTOP",
    "NIGHT BUS",
    "UNDERPASS",
    "RELAY 04",
    "LAST LIGHT",
];
const DIM: Color = Color::Rgb(106, 125, 133);
const GRID: Color = Color::Rgb(62, 80, 87);

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Layer {
    #[default]
    Spectrum,
    Scope,
    Waterfall,
    Map,
    Dial,
}
impl Layer {
    const ALL: [Self; 5] = [
        Self::Spectrum,
        Self::Scope,
        Self::Waterfall,
        Self::Map,
        Self::Dial,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Spectrum => "FFT",
            Self::Scope => "SCOPE",
            Self::Waterfall => "FALL",
            Self::Map => "MAP",
            Self::Dial => "DIAL",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Spectrum => Self::Scope,
            Self::Scope => Self::Waterfall,
            Self::Waterfall => Self::Map,
            Self::Map => Self::Dial,
            Self::Dial => Self::Spectrum,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Layer(Layer),
    Cycle,
    Hold,
    Tune,
    Move(isize),
    Station(usize),
    StepDial(i8),
    Scale,
    Decode,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Idle,
    Demo(usize),
    Track(u64),
}

pub(super) struct Wired {
    pub layer: Layer,
    pub dial: Dial,
    station: usize,
    tuned: Option<usize>,
    use_queue: bool,
    held: bool,
    origin: Instant,
    analyzer: Option<Analyzer>,
    signal: Signal,
    current: Option<Sample>,
    history: VecDeque<[f32; BANDS]>,
    last_frame: Option<u64>,
    source: Source,
}
impl Default for Wired {
    fn default() -> Self {
        Self {
            layer: Layer::default(),
            dial: Dial::default(),
            station: 0,
            tuned: None,
            use_queue: false,
            held: false,
            origin: Instant::now(),
            analyzer: None,
            signal: Signal::default(),
            current: None,
            history: VecDeque::new(),
            last_frame: None,
            source: Source::Idle,
        }
    }
}
impl Wired {
    pub fn enter(&mut self, app: &App, from: View, index: usize) {
        self.use_queue = from == View::Queue || (from != View::Songs && !app.queue.is_empty());
        self.station = match from {
            View::Songs | View::Queue => index,
            _ if self.use_queue => app.queue_index.unwrap_or(0),
            _ => 0,
        };
        self.tuned = None;
    }
    pub fn leave(&mut self) {
        self.signal = Signal::default();
        self.history.clear();
        self.current = None;
        self.last_frame = None;
        self.held = false;
        self.source = Source::Idle;
    }
    fn songs<'a>(&self, a: &'a App) -> &'a [Song] {
        if self.use_queue {
            &a.queue
        } else {
            &a.songs
        }
    }
    fn count(&self, a: &App) -> usize {
        let tracks = self.songs(a);
        if tracks.is_empty() {
            CALLSIGNS.len()
        } else {
            tracks.len()
        }
    }
    pub(super) fn move_by(&mut self, a: &App, delta: isize) {
        let n = self.count(a);
        self.station = self.station.saturating_add_signed(delta).min(n - 1);
    }
    fn tune(&mut self, a: &mut App) {
        let i = self.station;
        if self.songs(a).is_empty() {
            self.tuned = Some(i % CALLSIGNS.len());
            self.dial.set(dial::CARRIERS[i % CALLSIGNS.len()]);
            self.held = false;
            return;
        }
        if i >= self.songs(a).len() {
            return;
        }
        if !self.use_queue {
            a.end_wave();
            a.resume_position = None;
            a.queue = a.songs.clone();
            self.use_queue = true;
        }
        a.play_index(i);
    }
    fn clear_trace(&mut self) {
        self.current = None;
        self.history.clear();
        self.last_frame = None;
    }
    fn sample(&mut self, source: Source, tick: u64, s: Sample) {
        if self.source != source
            || self
                .last_frame
                .is_some_and(|last| last > tick || last.saturating_add(8) < tick)
        {
            self.clear_trace();
        }
        self.source = source;
        if self.last_frame != Some(tick) {
            if self.history.len() == 96 {
                self.history.pop_front();
            }
            self.history.push_back(s.bands);
            self.current = Some(s);
            self.last_frame = Some(tick);
        }
    }
    fn update(&mut self, a: &App) -> String {
        let demo = self.songs(a).is_empty() && a.playing_audio.is_none();
        let source = if a.playing_audio.is_some() {
            Source::Track(a.player_generation)
        } else if demo {
            Source::Demo(self.tuned.unwrap_or(0))
        } else {
            Source::Idle
        };
        if self.source != source {
            self.clear_trace();
            self.signal = Signal::default();
            self.source = source;
            self.held = false;
        }
        match source {
            Source::Demo(station) => {
                let tick = (self.origin.elapsed().as_secs_f64() * FPS as f64) as u64;
                if !self.held && self.last_frame != Some(tick) {
                    let s = self
                        .analyzer
                        .get_or_insert_with(Analyzer::default)
                        .demo(tick, station);
                    self.sample(source, tick, s);
                }
                format!("TEST OSC / {} Hz", [110, 147, 165, 196, 220, 262][station])
            }
            Source::Idle => {
                if a.loading_audio {
                    "BUFFERING".into()
                } else {
                    "NO CARRIER / выберите трек на карте".into()
                }
            }
            Source::Track(generation) => {
                if !self.held {
                    let tick = (a.visual_position() * FPS as f64) as u64;
                    self.signal
                        .update(generation, a.playing_audio.as_ref().unwrap().path(), tick);
                    if let Some(s) = self.signal.at(tick).cloned() {
                        self.sample(source, tick, s);
                    } else {
                        self.clear_trace();
                    }
                }
                if let Some(e) = &self.signal.error {
                    return e.clone();
                }
                if a.paused {
                    "PCM / PAUSE".into()
                } else if self.current.is_none() {
                    "PCM / SYNC".into()
                } else if a.player.as_ref().is_some_and(|p| !p.is_mpv) {
                    "PCM / ffplay ~".into()
                } else {
                    "PCM / TRACK".into()
                }
            }
        }
    }
}
impl Screen {
    pub(super) fn open_wired(&mut self, a: &App) {
        if self.view == View::Wired {
            self.back(a);
            return;
        }
        self.wired.enter(a, self.view, self.cursor);
        self.open(View::Wired);
    }
    pub(super) fn wired_command(&mut self, cmd: Command, a: &mut App) {
        match cmd {
            Command::Layer(layer) => self.wired.layer = layer,
            Command::Cycle => self.wired.layer = self.wired.layer.next(),
            Command::Hold => self.wired.held = !self.wired.held,
            Command::Tune => self.wired.tune(a),
            Command::StepDial(delta) => self.wired.dial.step(delta),
            Command::Decode => self.wired.dial.listen(),
            Command::Scale => (),
            Command::Move(n) => self.wired.move_by(a, n),
            Command::Station(i) => {
                if i >= self.wired.count(a) {
                    return;
                }
                let double = self.last_click.is_some_and(|(v, n, t)| {
                    v == View::Wired && n == i && t.elapsed() < Duration::from_millis(450)
                });
                self.last_click = Some((View::Wired, i, Instant::now()));
                self.wired.station = i;
                if double {
                    self.wired.tune(a);
                }
            }
        }
    }
    pub(super) fn draw_wired(&mut self, f: &mut Frame, a: &App, area: Rect, accent: Color) {
        let is_dial = self.wired.layer == Layer::Dial;
        let feed = if is_dial {
            if self.wired.source != Source::Idle {
                self.wired.leave();
            }
            String::from("RADIO / FICTION")
        } else {
            self.wired.update(a)
        };
        let [modes, top, plot, detail, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let mut bar = modes;
        for layer in Layer::ALL {
            let style = if layer == self.wired.layer {
                Style::new().fg(Color::Black).bg(accent).bold()
            } else {
                Style::new().fg(DIM)
            };
            self.button(
                f,
                &mut bar,
                &format!("[{}]", layer.name()),
                Hit::Wired(Command::Layer(layer)),
                style,
            );
        }
        let title = if self.wired.layer == Layer::Map {
            if self.wired.songs(a).is_empty() {
                "ROUTE / TEST CIRCUIT"
            } else if self.wired.use_queue {
                "ROUTE / QUEUE"
            } else {
                "ROUTE / SELECTION"
            }
        } else {
            &feed
        };
        let hold = if self.wired.held { " [HOLD]" } else { "" };
        f.render_widget(
            Paragraph::new(format!(" RX// {title}{hold}")).style(Style::new().fg(accent)),
            top,
        );
        if is_dial {
            let panel = Rect::new(plot.x, plot.y, plot.width, plot.height + detail.height);
            self.wired.dial.render(
                f,
                panel,
                accent,
                (self.wired.origin.elapsed().as_millis() / 100) as u64,
            );
            if let Some(scale) = Dial::scale(panel) {
                self.hits.push((scale, Hit::Wired(Command::Scale)));
            }
            let mut ctl = keys;
            for (s, c) in [
                ("[ -0.1 ]", Command::StepDial(-1)),
                ("[ +0.1 ]", Command::StepDial(1)),
                ("[Enter RX]", Command::Decode),
            ] {
                self.button(f, &mut ctl, s, Hit::Wired(c), Style::new().fg(accent));
            }
        } else if self.wired.layer == Layer::Map {
            self.wired.station = self.wired.station.min(self.wired.count(a) - 1);
            self.list_rect = plot;
            self.wired.map(f, plot, a, accent, &mut self.hits);
            let i = self.wired.station;
            let info = self
                .wired
                .songs(a)
                .get(i)
                .map(|s| clean(&format!("{} / {}", s.title, s.artist)))
                .unwrap_or_else(|| CALLSIGNS[i % 6].into());
            f.render_widget(
                Paragraph::new(format!(" [{:02}] {info}", i + 1)).style(Style::new().fg(accent)),
                detail,
            );
            let mut ctl = keys;
            for (s, c) in [
                ("[k <]", Command::Move(-1)),
                ("[j >]", Command::Move(1)),
                ("[Enter TUNE]", Command::Tune),
            ] {
                self.button(f, &mut ctl, s, Hit::Wired(c), Style::new().fg(DIM));
            }
        } else {
            self.wired.trace(f, plot, accent);
            let reading = self
                .wired
                .current
                .as_ref()
                .map(|s| {
                    if s.rms > 0.00001 {
                        format!("{:5.1} dBFS", 20.0 * s.rms.log10())
                    } else {
                        "  -inf dBFS".into()
                    }
                })
                .unwrap_or_else(|| "--- dBFS".into());
            let scale = match self.wired.layer {
                Layer::Spectrum | Layer::Waterfall => "32 Hz ........ 8 kHz",
                _ => "0 ms ........ 9.8 ms",
            };
            f.render_widget(
                Paragraph::new(format!(" {scale}   RMS {reading}")).style(Style::new().fg(DIM)),
                detail,
            );
            let mut ctl = keys;
            self.button(
                f,
                &mut ctl,
                "[m LAYER]",
                Hit::Wired(Command::Cycle),
                Style::new().fg(DIM),
            );
            self.button(
                f,
                &mut ctl,
                if self.wired.held {
                    "[h RELEASE]"
                } else {
                    "[h HOLD]"
                },
                Hit::Wired(Command::Hold),
                Style::new().fg(accent),
            );
        }
    }
}

fn cell(f: &mut Frame, area: Rect, x: usize, y: usize, glyph: char, color: Color) {
    if x < usize::from(area.width) && y < usize::from(area.height) {
        f.buffer_mut()[(area.x + x as u16, area.y + y as u16)]
            .set_char(glyph)
            .set_fg(color);
    }
}
fn text_at(f: &mut Frame, area: Rect, x: usize, y: usize, s: &str, color: Color) {
    for (offset, c) in s.chars().enumerate() {
        cell(f, area, x + offset, y, c, color);
    }
}
impl Wired {
    fn trace(&self, f: &mut Frame, area: Rect, accent: Color) {
        let w = usize::from(area.width);
        let h = usize::from(area.height);
        if w == 0 || h == 0 {
            return;
        }
        for y in 0..h {
            for x in 0..w {
                if x % 8 == 0 && y % 3 == 0 {
                    cell(f, area, x, y, '+', GRID);
                } else if y == h / 2 && self.layer == Layer::Scope {
                    cell(f, area, x, y, '-', GRID);
                }
            }
        }
        let Some(s) = self.current.as_ref() else {
            return;
        };
        match self.layer {
            Layer::Spectrum => {
                for x in 0..w {
                    let band = x * BANDS / w;
                    if w >= BANDS * 2 && x > 0 && (x - 1) * BANDS / w != band {
                        continue;
                    }
                    let height = (s.bands[band] * h as f32).round() as usize;
                    for k in 0..height {
                        let glyph = if k + 1 == height {
                            '='
                        } else if 2 * k < h {
                            ':'
                        } else {
                            '#'
                        };
                        cell(f, area, x, h - 1 - k, glyph, accent);
                    }
                }
            }
            Layer::Scope => {
                let mut last = None;
                for x in 0..w {
                    let v = s.wave[x * (s.wave.len() - 1) / w.saturating_sub(1).max(1)];
                    let y = ((1.0 - v.clamp(-1.0, 1.0)) * 0.5 * (h - 1) as f32).round() as usize;
                    if let Some(old) = last {
                        let old: usize = old;
                        for row in old.min(y) + 1..old.max(y) {
                            cell(f, area, x, row, '|', accent);
                        }
                    }
                    cell(f, area, x, y, '*', accent);
                    last = Some(y);
                }
            }
            Layer::Waterfall => {
                const INK: &[u8] = b" .:-=+*#%@";
                for (age, row) in self.history.iter().rev().take(h).enumerate() {
                    for x in 0..w {
                        let level = (row[x * BANDS / w] * (INK.len() - 1) as f32).round() as usize;
                        if level > 0 {
                            cell(f, area, x, h - 1 - age, INK[level] as char, accent);
                        }
                    }
                }
            }
            Layer::Map | Layer::Dial => (),
        }
    }

    fn map(&self, f: &mut Frame, area: Rect, a: &App, accent: Color, hits: &mut Vec<(Rect, Hit)>) {
        let w = usize::from(area.width);
        let h = usize::from(area.height);
        if w < 7 || h == 0 {
            return;
        }
        let count = self.count(a);
        let rows_max = (h / 4).clamp(1, 4);
        let cols = (w / 15)
            .clamp(1, 5)
            .min(count)
            .min(if rows_max >= 2 && count >= 4 {
                count.div_ceil(2)
            } else {
                count
            });
        let rows = rows_max.min(count.div_ceil(cols));
        let page = cols * rows;
        let start = self.station / page * page;
        let pulse = self.last_frame.unwrap_or(0) as usize;
        let tracks = self.songs(a);
        let live = if tracks.is_empty() {
            Some(self.tuned.unwrap_or(0))
        } else if self.use_queue && a.player.is_some() {
            a.queue_index
        } else {
            None
        };
        let skyline = h >= 9;
        // Low rooftops, aerials and a trunk of suspended wires beneath the stations.
        if skyline {
            for x in 0..w {
                let b = x / 7;
                let roof = h - 1 - ((b * 13 + 3) % 3);
                cell(f, area, x, roof, if x % 7 == 6 { '+' } else { '_' }, GRID);
                for y in roof + 1..h {
                    cell(
                        f,
                        area,
                        x,
                        y,
                        if x % 7 == 6 {
                            '|'
                        } else if (x + y) % 3 == 0 {
                            ':'
                        } else {
                            ' '
                        },
                        GRID,
                    );
                }
                if b % 3 == 0 && x % 7 == 2 && roof > 1 {
                    cell(f, area, x, roof - 1, '|', GRID);
                    cell(f, area, x, roof - 2, 'T', GRID);
                }
            }
        }
        let route_h = if skyline { h - 3 } else { h };
        let mut prev = None;
        for (local, i) in (start..count).take(page).enumerate() {
            let row = local / cols;
            let col = if row % 2 == 0 {
                local % cols
            } else {
                cols - 1 - local % cols
            };
            let x = (col * w / cols) + 1;
            let y = ((2 * row + 1) * route_h / (2 * rows)).min(route_h - 1);
            if let Some((px, py)) = prev {
                let px: usize = px;
                if y == py {
                    for j in px.min(x) + 5..px.max(x) {
                        cell(
                            f,
                            area,
                            j,
                            y,
                            if (j + pulse).is_multiple_of(13) {
                                'o'
                            } else {
                                '-'
                            },
                            GRID,
                        );
                    }
                } else {
                    for k in py + 1..y {
                        cell(f, area, x + 2, k, '|', GRID);
                    }
                }
            }
            let label = format!("[{:02}]", i + 1);
            let selected = i == self.station;
            let color = if selected {
                accent
            } else if live == Some(i) {
                Color::White
            } else {
                DIM
            };
            text_at(f, area, x, y, &label, color);
            if selected {
                cell(f, area, x - 1, y, '>', accent);
            }
            if live == Some(i) {
                cell(f, area, x + label.len(), y, '*', accent);
            }
            let width = (w / cols - 1).min(w - x);
            let show_name = y + 1 < route_h && route_h / rows >= 3;
            if show_name {
                let s = tracks
                    .get(i)
                    .map(|s| clean(&s.title))
                    .unwrap_or_else(|| CALLSIGNS[i % 6].into());
                f.render_widget(
                    Paragraph::new(s).style(Style::new().fg(color)),
                    Rect::new(area.x + x as u16, area.y + y as u16 + 1, width as u16, 1),
                );
            }
            let hit = Rect::new(
                area.x + x as u16 - 1,
                area.y + y as u16,
                (width + 1) as u16,
                1 + u16::from(show_name),
            );
            hits.push((hit, Hit::Wired(Command::Station(i))));
            prev = Some((x, y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::{art::Mode, Hit, Picker};
    use ratatui::{backend::TestBackend, Terminal};
    #[test]
    fn desk_is_reachable_before_login_and_in_small_terminals() {
        let a = App::new(None);
        let mut screen = Screen::new(Picker::halfblocks(), Mode::Off);
        screen.open_wired(&a);
        for (w, h) in [(32, 11), (50, 16), (110, 36)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            for layer in Layer::ALL {
                screen.wired.layer = layer;
                term.draw(|f| screen.draw(f, &a)).unwrap();
                assert!(screen
                    .hits
                    .iter()
                    .any(|(_, hit)| *hit == Hit::Wired(Command::Layer(layer))));
            }
        }
        screen.open_wired(&a);
        assert_eq!(screen.view, View::Login);
    }
    #[test]
    fn map_preserves_the_original_index_and_uses_actual_titles() {
        let mut a = App::new(None);
        a.songs = (0..60)
            .map(|i| Song {
                id: format!("id{i}"),
                title: format!("Receiver {i}"),
                ..Default::default()
            })
            .collect();
        let mut s = Screen::new(Picker::halfblocks(), Mode::Off);
        s.root(View::Songs);
        s.cursor = 37;
        s.open_wired(&a);
        s.wired.layer = Layer::Map;
        let mut t = Terminal::new(TestBackend::new(72, 20)).unwrap();
        t.draw(|f| s.draw(f, &a)).unwrap();
        assert!(s
            .hits
            .iter()
            .any(|(_, hit)| *hit == Hit::Wired(Command::Station(37))));
        assert!(t
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("Receiver 37"));
        s.wired_command(Command::Move(1), &mut a);
        s.wired_command(Command::Tune, &mut a);
        assert!(s.wired.use_queue);
        assert_eq!(a.queue[s.wired.station].id, "id38");
    }
}
