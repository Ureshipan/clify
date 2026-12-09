//! A fictional radio dial. Tuning and decoding are entirely local and silent.
use super::*;

pub(super) const CARRIERS: [u8; 6] = [9, 31, 57, 79, 103, 133];
const MESSAGES: [&str; 6] = [
    "В будке под мостом горит лампа. Сегодня дежуришь ты.",
    "Кто-то снова натянул провод между нашими крышами.",
    "Последний автобус в депо. Его приёмник ещё работает.",
    "У воды слышно оба берега сразу. Оставь линию открытой.",
    "Четвёртое реле щёлкнуло раньше, чем пришёл вызов.",
    "Утро. В окне напротив погас последний зелёный пиксель.",
];
const MAX: u8 = 140;
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::tui) struct Dial {
    position: u8,
    heard: u8,
    #[serde(skip)]
    reply: Option<&'static str>,
}
impl Dial {
    fn nearest(self) -> (usize, u8) {
        CARRIERS
            .iter()
            .enumerate()
            .map(|(i, f)| (i, f.abs_diff(self.position)))
            .min_by_key(|&(_, d)| d)
            .unwrap()
    }
    pub(super) fn set(&mut self, position: u8) {
        self.position = position.min(MAX);
        self.reply = None;
    }
    pub(super) fn step(&mut self, delta: i8) {
        self.set(self.position.saturating_add_signed(delta));
    }
    pub(in crate::tui) fn click(&mut self, offset: u16, width: u16) {
        if width > 1 {
            self.set(((u32::from(offset) * u32::from(MAX)) / (u32::from(width) - 1)) as u8);
        }
    }
    pub(super) fn listen(&mut self) {
        let (i, d) = self.nearest();
        if d <= 1 {
            self.heard |= 1 << i;
            self.reply = Some(MESSAGES[i]);
        } else {
            self.reply = Some("Помехи. Настройте частоту по индикатору сигнала.");
        }
    }
    pub(super) fn render(self, f: &mut Frame, area: Rect, color: Color, tick: u64) {
        if area.is_empty() {
            return;
        }
        let (nearest, dist) = self.nearest();
        let strength = 12usize.saturating_sub(usize::from(dist));
        let f10 = 760 + u16::from(self.position);
        let ident = if dist <= 1 {
            CALLSIGNS[nearest]
        } else {
            "SEARCH"
        };
        let channels = (self.heard & 63).count_ones();
        let [meter, city, freq, story] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(if area.height >= 6 { 2 } else { 1 }),
        ])
        .areas(area);
        let bars = format!("{}{}", "#".repeat(strength), ".".repeat(12 - strength));
        f.render_widget(
            Paragraph::new(format!(
                " {:02}.{} MHz  [{bars}]  {ident}  {channels}/6",
                f10 / 10,
                f10 % 10
            ))
            .style(Style::new().fg(color)),
            meter,
        );
        draw_city(f, city, color, tick, strength);
        let w = usize::from(freq.width);
        if w > 0 && freq.height > 0 {
            for x in 0..w {
                cell(f, freq, x, 0, if x % 5 == 0 { '|' } else { '-' }, DIM);
            }
            let dial_x = usize::from(self.position.min(MAX)) * (w - 1) / usize::from(MAX);
            cell(f, freq, dial_x, 0, '^', color);
        }
        let message = self.reply.unwrap_or(if dist <= 1 {
            "Несущая устойчива. Enter — принять передачу."
        } else {
            "Поймайте несущую. Клик по шкале — грубо, [ и ] — точно."
        });
        f.render_widget(
            Paragraph::new(message)
                .wrap(super::super::Wrap { trim: true })
                .style(Style::new().fg(color)),
            story,
        );
    }
    pub(super) fn scale(area: Rect) -> Option<Rect> {
        if area.height < 4 {
            return None;
        }
        let text = if area.height >= 6 { 2 } else { 1 };
        Some(Rect::new(area.x, area.bottom() - 1 - text, area.width, 1))
    }
}
fn draw_city(f: &mut Frame, area: Rect, color: Color, tick: u64, strength: usize) {
    let w = usize::from(area.width);
    let h = usize::from(area.height);
    if w < 10 || h < 3 {
        return;
    }
    let ground = h - 1;
    // The skyline sits behind the near pair of transmission towers.
    for x in 0..w {
        let block = x / 6;
        let roof = ground - (1 + (block * 31 % 7)).min(h / 3);
        cell(f, area, x, roof, if x % 6 == 5 { '+' } else { '_' }, GRID);
        for y in roof + 1..h {
            cell(
                f,
                area,
                x,
                y,
                if x % 6 == 5 {
                    '|'
                } else if (x + y) % 3 == 0 {
                    ':'
                } else {
                    ' '
                },
                GRID,
            );
        }
    }
    let left = w / 5;
    let right = w - w / 5;
    let top = (h / 6).max(1);
    let ink = if strength > 7 { color } else { DIM };
    for x in left..=right {
        let t = (x - left) as f32 / (right - left) as f32;
        let sag = (4.0 * t * (1.0 - t) * (h as f32 * 0.23)).round() as usize;
        for height in [top, top + 2] {
            let strand = if (x - left) % 11 == 0 { '+' } else { '_' };
            cell(f, area, x, height + sag, strand, GRID);
        }
    }
    let packet = left + ((tick / 2) as usize % (right - left + 1));
    let t = (packet - left) as f32 / (right - left) as f32;
    cell(
        f,
        area,
        packet,
        top + (4.0 * t * (1.0 - t) * h as f32 * 0.23).round() as usize,
        if strength >= 9 { '@' } else { 'o' },
        color,
    );
    for mid in [left, right] {
        cell(f, area, mid, top.saturating_sub(1), '^', ink);
        for y in top..h {
            let d = y - top;
            let leg = 1 + d * 4 / (h - top);
            cell(f, area, mid.saturating_sub(leg), y, '/', ink);
            cell(f, area, mid + leg, y, '\\', ink);
            cell(f, area, mid, y, if d % 3 == 0 { 'X' } else { '|' }, ink);
            if d == 0 || d == 2 {
                let arm = if d == 0 { 3 } else { 4 };
                for x in mid.saturating_sub(arm)..=(mid + arm).min(w - 1) {
                    cell(f, area, x, y, '-', ink);
                }
                cell(f, area, mid, y, '+', color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stations_lock_and_persist_without_duplicates() {
        let mut d = Dial::default();
        d.listen();
        assert_eq!(d.heard, 0);
        for f in CARRIERS {
            d.set(f);
            d.listen();
            d.listen();
        }
        let restored: Dial = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(restored.heard, 63);
        assert_eq!(restored.position, 133);
        d.click(0, 51);
        assert_eq!(d.position, 0);
        d.click(50, 51);
        assert_eq!(d.position, 140);
    }
}
