//! Encode the highlighted album outside the input loop. Only the latest request is kept.
use super::*;
use ansi_to_tui::IntoText;
use ratatui::layout::Size;
use ratatui_image::{
    picker::{Picker, ProtocolType},
    protocol::Protocol,
    Image, Resize,
};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    #[default]
    Auto,
    Kitty,
    Iterm2,
    Sixel,
    Chafa,
    Blocks,
    Off,
}

impl Mode {
    pub const ALL: [Self; 7] = [
        Self::Auto,
        Self::Kitty,
        Self::Iterm2,
        Self::Sixel,
        Self::Chafa,
        Self::Blocks,
        Self::Off,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Kitty => "kitty",
            Self::Iterm2 => "iterm2",
            Self::Sixel => "sixel",
            Self::Chafa => "chafa",
            Self::Blocks => "blocks",
            Self::Off => "off",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.name() == name || (*mode == Self::Iterm2 && name == "iterm"))
    }
}

enum Picture {
    Graphics(Protocol),
    Symbols(Text<'static>),
}

fn encode(mut picker: Picker, mode: Mode, bytes: &[u8], size: Size) -> Result<Picture, String> {
    if mode == Mode::Chafa {
        // A private temporary file also works when the media cache is disabled.
        let mut file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        let output = Command::new("chafa")
            .args([
                "--format=symbols",
                "--colors=full",
                "--animate=off",
                "--size",
                &format!("{}x{}", size.width, size.height),
                "--",
            ])
            .arg(file.path())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Chafa: {e}. Установите chafa или выберите blocks."))?;
        if !output.status.success() {
            return Err("Chafa не смог прочитать обложку".into());
        }
        return output
            .stdout
            .into_text()
            .map(Picture::Symbols)
            .map_err(|e| e.to_string());
    }
    let kind = match mode {
        Mode::Auto => picker.protocol_type(),
        Mode::Blocks => ProtocolType::Halfblocks,
        Mode::Iterm2 => ProtocolType::Iterm2,
        Mode::Kitty => ProtocolType::Kitty,
        Mode::Sixel => ProtocolType::Sixel,
        _ => return Err("Обложки отключены".into()),
    };
    picker.set_protocol_type(kind);
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    picker
        .new_protocol(
            img,
            size,
            Resize::Scale(Some(image::imageops::FilterType::Triangle)),
        )
        .map(Picture::Graphics)
        .map_err(|e| e.to_string())
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    session: u64,
    id: String,
    size: Size,
    mode: Mode,
}

struct Job {
    key: Key,
    client: Client,
}
#[derive(Default)]
struct Pending {
    next: Option<Job>,
    closed: bool,
}

pub(super) struct Artwork {
    pub mode: Mode,
    pub detected: ProtocolType,
    wanted: Option<Key>,
    changed: Instant,
    sent: bool,
    picture: Option<Result<Picture, String>>,
    pending: Arc<(Mutex<Pending>, Condvar)>,
    results: Receiver<(Key, Result<Picture, String>)>,
}
impl Artwork {
    pub fn new(picker: Picker, mode: Mode) -> Self {
        let detected = picker.protocol_type();
        let pending = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let mailbox = pending.clone();
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || loop {
            let (lock, wake) = &*mailbox;
            let mut state = wake
                .wait_while(lock.lock().unwrap(), |s| s.next.is_none() && !s.closed)
                .unwrap();
            if state.closed {
                break;
            }
            let job = state.next.take().unwrap();
            drop(state);
            let result = job
                .client
                .cover(&job.key.id)
                .and_then(|bytes| encode(picker.clone(), job.key.mode, &bytes, job.key.size));
            if tx.send((job.key, result)).is_err() {
                break;
            }
        });
        Self {
            mode,
            detected,
            wanted: None,
            changed: Instant::now(),
            sent: false,
            picture: None,
            pending,
            results,
        }
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, app: &App, id: Option<&str>) {
        let key = id
            .filter(|_| self.mode != Mode::Off && area.width > 0 && area.height > 0)
            .map(|id| Key {
                session: app.session_revision,
                id: id.into(),
                mode: self.mode,
                size: area.as_size(),
            });
        if self.wanted != key {
            self.wanted = key;
            self.pending.0.lock().unwrap().next = None;
            self.changed = Instant::now();
            self.picture = None;
            self.sent = false;
        }
        for (key, result) in self.results.try_iter() {
            if Some(&key) == self.wanted.as_ref() {
                self.picture = Some(result);
            }
        }
        if !self.sent && self.changed.elapsed() >= Duration::from_millis(120) {
            if let (Some(key), Some(client)) = (self.wanted.clone(), app.client.clone()) {
                self.pending.0.lock().unwrap().next = Some(Job { key, client });
                self.pending.1.notify_one();
                self.sent = true;
            }
        }
        match &self.picture {
            Some(Ok(Picture::Graphics(p))) => f.render_widget(Image::new(p), area),
            Some(Ok(Picture::Symbols(t))) => f.render_widget(Paragraph::new(t.clone()), area),
            other => {
                let label = match other {
                    Some(Err(e)) => clean(e),
                    _ if self.wanted.is_some() => "Загрузка…".into(),
                    _ => "Нет обложки".into(),
                };
                f.render_widget(
                    Paragraph::new(label)
                        .wrap(Wrap { trim: true })
                        .style(Style::new().fg(Color::DarkGray)),
                    area,
                );
            }
        }
    }
}
impl Drop for Artwork {
    fn drop(&mut self) {
        self.pending.0.lock().unwrap().closed = true;
        self.pending.1.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use std::io::Cursor;

    #[test]
    fn raster_protocols_write_distinct_image_sequences_and_blocks_write_cells() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            32,
            image::Rgb([32, 177, 93]),
        ));
        let mut bytes = Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        for (mode, signature) in [
            (Mode::Kitty, "_G"),
            (Mode::Iterm2, "1337;File="),
            (Mode::Sixel, "q"),
            (Mode::Blocks, "▀"),
        ] {
            let Picture::Graphics(p) =
                encode(Picker::halfblocks(), mode, bytes.get_ref(), Size::new(8, 4)).unwrap()
            else {
                panic!()
            };
            let mut t = ratatui::Terminal::new(TestBackend::new(8, 4)).unwrap();
            t.draw(|f| f.render_widget(Image::new(&p), f.area()))
                .unwrap();
            let cells = t
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            if mode == Mode::Blocks {
                assert!(
                    cells.contains('▀')
                        || cells.contains('▄')
                        || t.backend()
                            .buffer()
                            .content()
                            .iter()
                            .any(|c| matches!(c.bg, Color::Rgb(..)))
                );
            } else {
                assert!(cells.contains(signature), "{}: {:?}", mode.name(), cells);
            }
        }
    }
}
