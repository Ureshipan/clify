//! Windowed analysis of the cached audio file. At most one decoder is active per screen.
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::{
    collections::VecDeque,
    f32::consts::TAU,
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
};

pub const BANDS: usize = 32;
pub const POINTS: usize = 80;
pub const FPS: usize = 16;
const WINDOW: usize = 1024;
const RATE: usize = WINDOW * FPS;
const HISTORY: usize = FPS * 4;

#[derive(Clone)]
pub struct Sample {
    pub bands: [f32; BANDS],
    pub wave: [f32; POINTS],
    pub rms: f32,
}

pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    hann: [f32; WINDOW],
    scratch: Vec<Complex32>,
}

impl Default for Analyzer {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        Self {
            fft,
            scratch,
            hann: std::array::from_fn(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos()),
        }
    }
}

impl Analyzer {
    pub fn analyze(&mut self, pcm: &[f32; WINDOW]) -> Sample {
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / WINDOW as f32).sqrt();
        let mut bins: [Complex32; WINDOW] =
            std::array::from_fn(|i| Complex32::new(pcm[i] * self.hann[i], 0.0));
        self.fft.process_with_scratch(&mut bins, &mut self.scratch);
        // Geometric band edges above the DC bin. Use peak magnitude in each band.
        let mut bands = [0.0f32; BANDS];
        for (k, bin) in bins.iter().take(WINDOW / 2 + 1).enumerate().skip(1) {
            let hz = (k * RATE / WINDOW) as f32;
            let index = ((hz / 32.0).log2() * 4.0).clamp(0.0, (BANDS - 1) as f32) as usize;
            let magnitude = bin.norm() * (4.0 / WINDOW as f32);
            let scaled = (1.0 + magnitude.max(0.001).log10() / 3.0).clamp(0.0, 1.0);
            bands[index] = bands[index].max(scaled);
        }
        // Display a short, triggered time window to keep periodic waveforms readable.
        let start = pcm
            .windows(2)
            .take(WINDOW / 2)
            .position(|p| p[0] <= 0.0 && p[1] > 0.0)
            .unwrap_or(0);
        let wave = std::array::from_fn(|i| pcm[start + i * 2]);
        Sample { bands, wave, rms }
    }

    pub fn demo(&mut self, tick: u64, station: usize) -> Sample {
        let t = tick as f32 / FPS as f32;
        let note = [110.0, 146.83, 164.81, 196.0, 220.0, 261.63][station % 6];
        let beat = (-5.0 * (t * 1.6).fract()).exp();
        let pcm = std::array::from_fn(|i| {
            let phase = TAU * (t + i as f32 / RATE as f32);
            0.45 * beat * (phase * note / 2.0).sin()
                + 0.26 * (phase * note).sin()
                + 0.15 * (phase * note * 3.0 + t.sin() * 2.0).sin()
                + 0.07 * beat * (phase * note * 12.0).sin()
        });
        self.analyze(&pcm)
    }
}

enum Output {
    Frame(Box<Sample>),
    End,
    Failed(String),
}

struct Decoder {
    // Drop the receiver first to unblock a worker waiting to send.
    rx: Option<Receiver<Output>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Decoder {
    fn start(path: &Path, frame: u64) -> Result<Self, String> {
        let mut child = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-ss",
                &format!("{:.6}", frame as f64 / FPS as f64),
                "-i",
            ])
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ac",
                "1",
                "-ar",
                &RATE.to_string(),
                "-f",
                "s16le",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    "Для анализа установите ffmpeg в PATH".into()
                } else {
                    format!("ffmpeg: {e}")
                }
            })?;
        let stdout = child.stdout.take().unwrap();
        let child = Arc::new(Mutex::new(Some(child)));
        let handle = child.clone();
        let (tx, rx) = mpsc::sync_channel(FPS);
        std::thread::spawn(move || {
            let result = read_frames(stdout, &tx);
            // EOF can arrive a little before process exit. Never hold the lock while waiting.
            let status = loop {
                let mut guard = handle.lock().unwrap();
                let Some(process) = guard.as_mut() else {
                    return;
                };
                match process.try_wait() {
                    Ok(None) => {
                        drop(guard);
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    status => {
                        break status;
                    }
                }
            };
            let output = if result.is_ok() && status.is_ok_and(|s| s.is_some_and(|s| s.success())) {
                Output::End
            } else {
                Output::Failed("Не удалось декодировать аудио".into())
            };
            let _ = tx.send(output);
        });
        Ok(Self {
            rx: Some(rx),
            child,
        })
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.rx.take();
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn read_frames(mut reader: impl Read, tx: &SyncSender<Output>) -> io::Result<()> {
    let mut analyzer = Analyzer::default();
    let mut bytes = [0u8; WINDOW * 2];
    loop {
        let mut n = 0;
        while n < bytes.len() {
            let read = reader.read(&mut bytes[n..])?;
            if read == 0 {
                break;
            }
            n += read;
        }
        if n < 2 {
            return Ok(());
        }
        bytes[n..].fill(0);
        let samples = std::array::from_fn(|i| {
            i16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]) as f32 / 32768.0
        });
        if tx
            .send(Output::Frame(Box::new(analyzer.analyze(&samples))))
            .is_err()
            || n < bytes.len()
        {
            return Ok(());
        }
    }
}

#[derive(Default)]
pub struct Signal {
    source: Option<u64>,
    first: u64,
    frames: VecDeque<Sample>,
    decoder: Option<Decoder>,
    eof: bool,
    pub error: Option<String>,
}
impl Signal {
    pub fn update(&mut self, generation: u64, path: &Path, frame: u64) {
        if self.source != Some(generation)
            || frame < self.first
            || (self.error.is_none()
                && !self.eof
                && frame > self.first + self.frames.len() as u64 + FPS as u64 * 2)
        {
            *self = Self {
                source: Some(generation),
                first: frame,
                ..Self::default()
            };
            match Decoder::start(path, frame) {
                Ok(decoder) => self.decoder = Some(decoder),
                Err(message) => self.error = Some(message),
            }
        }
        let Some(decoder) = &self.decoder else {
            return;
        };
        let rx = decoder.rx.as_ref().unwrap();
        while self.first + self.frames.len() as u64 <= frame + FPS as u64 {
            match rx.try_recv() {
                Ok(Output::Frame(sample)) => {
                    if self.frames.len() == HISTORY {
                        self.frames.pop_front();
                        self.first += 1;
                    }
                    self.frames.push_back(*sample);
                }
                Ok(Output::Failed(e)) => {
                    self.error = Some(e);
                    self.decoder = None;
                    break;
                }
                Ok(Output::End) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.eof = true;
                    self.decoder = None;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
    }
    pub fn at(&self, frame: u64) -> Option<&Sample> {
        self.frames
            .get(usize::try_from(frame.checked_sub(self.first)?).ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hz: f32) -> [f32; WINDOW] {
        std::array::from_fn(|i| 0.5 * (TAU * i as f32 * hz / RATE as f32).sin())
    }
    fn peak(s: &Sample) -> usize {
        s.bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0
    }
    #[test]
    fn spectrum_distinguishes_octaves_and_silence() {
        let mut analyzer = Analyzer::default();
        for (hz, band) in [(128.0, 8), (2048.0, 24)] {
            let s = analyzer.analyze(&tone(hz));
            assert_eq!(peak(&s), band);
            assert!((s.rms - 0.5 / 2f32.sqrt()).abs() < 0.001);
            assert!(s.wave.iter().any(|&v| v > 0.4));
        }
        let s = analyzer.analyze(&[0.0; WINDOW]);
        assert_eq!(s.rms, 0.0);
        assert_eq!(s.bands, [0.0; BANDS]);
    }
    #[test]
    fn ffmpeg_decodes_cached_wav_and_repositions() {
        use std::{
            io::Write,
            thread,
            time::{Duration, Instant},
        };
        if Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_err()
        {
            return;
        }
        let mut f = tempfile::NamedTempFile::new().unwrap();
        let size = (RATE * 10 * 2) as u32;
        // A WAV file with no filename extension, as in the actual cache.
        let mut header = Vec::from(*b"RIFF");
        header.extend((size + 36).to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16u32.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend((RATE as u32).to_le_bytes());
        header.extend((RATE as u32 * 2).to_le_bytes());
        header.extend(2u16.to_le_bytes());
        header.extend(16u16.to_le_bytes());
        header.extend(b"data");
        header.extend(size.to_le_bytes());
        f.write_all(&header).unwrap();
        for frame in 0..FPS * 10 {
            let pcm = tone(if frame < FPS * 5 { 128.0 } else { 2048.0 });
            let data: Vec<_> = pcm
                .into_iter()
                .flat_map(|x| ((x * 32768.0) as i16).to_le_bytes())
                .collect();
            f.write_all(&data).unwrap();
        }
        f.flush().unwrap();
        let mut signal = Signal::default();
        for (pos, wanted) in [(0, 8), (FPS as u64 * 7, 24), (0, 8)] {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                signal.update(1, f.path(), pos);
                if let Some(s) = signal.at(pos) {
                    assert_eq!(peak(s), wanted);
                    break;
                }
                assert!(
                    signal.error.is_none() && Instant::now() < deadline,
                    "{:?}",
                    signal.error
                );
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
