use super::*;
use ratatui::{
    layout::{Constraint, Layout},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Gauge},
};

const MUTED: Color = Color::Rgb(145, 156, 162);
const EDGE: Color = Color::Rgb(77, 88, 96);
const PALETTES: [Color; 4] = [
    Color::Rgb(128, 223, 174),
    Color::Rgb(126, 197, 245),
    Color::Rgb(213, 161, 243),
    Color::Rgb(249, 183, 120),
];

impl Screen {
    pub(super) fn button(
        &mut self,
        f: &mut Frame,
        bar: &mut Rect,
        text: &str,
        hit: Hit,
        style: Style,
    ) {
        let w = UnicodeWidthStr::width(text) as u16;
        if bar.width < w {
            return;
        }
        let area = Rect::new(bar.x, bar.y, w, 1);
        f.render_widget(Paragraph::new(text).style(style), area);
        self.hits.push((area, hit));
        bar.x += w;
        bar.width -= w;
    }
    pub(super) fn draw(&mut self, f: &mut Frame, a: &App) {
        self.hits.clear();
        self.list_rect = Rect::default();
        let area = f.area();
        let accent = PALETTES[a.palette];
        self.small = area.width < 32 || area.height < 11;
        if self.small {
            f.render_widget(
                Paragraph::new("CLIFY\nУвеличьте терминал до 32×11.\nq · выход")
                    .wrap(Wrap { trim: true }),
                area,
            );
            return;
        }
        let [header, tabs, toolbar, body, now, progress, controls, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(2),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let mut h = header;
        self.button(
            f,
            &mut h,
            " CLIFY ",
            Hit::Tab(0),
            Style::new().fg(Color::Black).bg(accent).bold(),
        );
        f.render_widget(
            Paragraph::new(if a.client.is_some() {
                format!("  {}", clean(&a.username))
            } else {
                "  Navidrome".into()
            })
            .style(Style::new().fg(MUTED)),
            h,
        );
        let mut right = Rect::new(header.right() - 27, header.y, 27, 1);
        self.button(
            f,
            &mut right,
            " [v]WIRED ",
            Hit::OpenWired,
            Style::new().fg(accent).bold(),
        );
        self.button(
            f,
            &mut right,
            " ? помощь ",
            Hit::Help,
            Style::new().fg(accent),
        );
        self.button(f, &mut right, " выход ", Hit::Quit, Style::new().fg(MUTED));
        let compact = area.width < 68;
        let mut bar = tabs;
        for (i, (v, name)) in TABS.iter().enumerate() {
            let active = self.view != View::Wired
                && self.tab == i
                && (a.client.is_some() || self.view != View::Login);
            let name = if compact {
                ["Муз", "Пл", "Оч", "FM", "⚙"][i]
            } else {
                name
            };
            let text = format!(" {} {} ", i + 1, name);
            let style = if active {
                Style::new().bg(accent).fg(Color::Black).bold()
            } else if a.client.is_none() && *v != View::Settings {
                Style::new().fg(EDGE)
            } else {
                Style::new().fg(MUTED)
            };
            self.button(f, &mut bar, &text, Hit::Tab(i), style);
        }
        let mut bar = toolbar;
        self.button(
            f,
            &mut bar,
            if self.view == View::Wired {
                " < Назад "
            } else {
                " ‹ Назад "
            },
            Hit::Back,
            Style::new().fg(MUTED),
        );
        if a.client.is_some() {
            self.button(
                f,
                &mut bar,
                " / Поиск ",
                Hit::Search,
                Style::new().fg(accent),
            );
            if matches!(
                self.view,
                View::Songs | View::Queue | View::Albums | View::Playlists
            ) {
                self.button(
                    f,
                    &mut bar,
                    " a Действия ",
                    Hit::Actions,
                    Style::new().fg(accent),
                );
            }
        }
        if self.view == View::Wired {
            self.draw_wired(f, a, body, accent);
        } else {
            self.draw_browser(f, a, body, accent);
        }
        let song = a.queue_index.and_then(|i| a.queue.get(i));
        let state = if a.loading_audio {
            "Загрузка"
        } else if a.paused && a.player.is_some() {
            "Пауза"
        } else if a.player.is_some() {
            "Играет"
        } else {
            "Стоп"
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!(" {state}  "), Style::new().fg(accent).bold()),
                Span::raw(
                    song.map(|s| clean(&format!("{} · {}", s.title, s.artist)))
                        .unwrap_or_default(),
                ),
            ])),
            now,
        );
        let [track, clock] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(15)]).areas(progress);
        let frac = if a.duration > 0.0 {
            (a.position / a.duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        f.render_widget(
            Gauge::default()
                .ratio(frac)
                .label("")
                .gauge_style(Style::new().fg(accent).bg(EDGE)),
            track,
        );
        self.hits.push((track, Hit::Seek(0, 0)));
        f.render_widget(
            Paragraph::new(format!(
                " {} / {}",
                time(a.position as u64),
                time(a.duration as u64)
            ))
            .style(Style::new().fg(MUTED)),
            clock,
        );
        let mut bar = controls;
        let buttons = if self.view == View::Wired {
            [
                (" p < ", Hit::Previous),
                (" [>||] ", Hit::Play),
                (" n > ", Hit::Next),
                (" x [] ", Hit::Stop),
                (" - ", Hit::Vol(-5)),
                (" + ", Hit::Vol(5)),
            ]
        } else {
            [
                (" p ‹ ", Hit::Previous),
                (" ␣ ▶Ⅱ ", Hit::Play),
                (" n › ", Hit::Next),
                (" x ■ ", Hit::Stop),
                (" − ", Hit::Vol(-5)),
                (" + ", Hit::Vol(5)),
            ]
        };
        for (label, cmd) in buttons {
            self.button(f, &mut bar, label, cmd, Style::new().fg(accent));
        }
        f.render_widget(
            Paragraph::new(if compact {
                format!("{}%", a.volume)
            } else if self.view == View::Wired {
                format!("{}%     m: layer   v: exit WIRED   ?: keys", a.volume)
            } else {
                format!("{}%     ↑↓ выбор   Enter открыть   ? клавиши", a.volume)
            })
            .style(Style::new().fg(MUTED)),
            bar,
        );
        let mut status_text = status;
        self.button(
            f,
            &mut status_text,
            " [F2] ",
            Hit::Status,
            Style::new().fg(accent),
        );
        self.hits.push((status_text, Hit::Status));
        f.render_widget(
            Paragraph::new(format!(
                " {}{}",
                if a.busy { "… " } else { "" },
                clean(&a.status)
            ))
            .style(Style::new().fg(MUTED)),
            status_text,
        );
        if let Some(detail) = &self.status_details {
            self.hits.clear();
            f.render_widget(Clear, area);
            let border = frame("Подробности статуса", accent);
            let inner = border.inner(area);
            f.render_widget(border, area);
            let [content, footer] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
            let text = Paragraph::new(detail.as_str()).wrap(Wrap { trim: true });
            self.status_max_scroll = text
                .line_count(content.width)
                .saturating_sub(content.height.into())
                .min(u16::MAX as usize) as u16;
            self.status_scroll = self.status_scroll.min(self.status_max_scroll);
            self.list_rect = content;
            f.render_widget(text.scroll((self.status_scroll, 0)), content);
            let mut bar = footer;
            self.button(
                f,
                &mut bar,
                " Esc · Закрыть ",
                Hit::Status,
                Style::new().bg(accent).fg(Color::Black),
            );
            if self.status_max_scroll > 0 {
                f.render_widget(Paragraph::new(" ↑↓ · прокрутка"), bar);
            }
        } else if self.editor.is_some() {
            self.draw_editor(f, accent);
        }
    }
    fn draw_browser(&mut self, f: &mut Frame, a: &App, body: Rect, accent: Color) {
        let side = body.width >= 68
            && self.art.mode != Mode::Off
            && matches!(
                self.view,
                View::Songs | View::Albums | View::Queue | View::Wave | View::Lyrics
            );
        let (list, panel) = if side {
            let [l, p] = Layout::horizontal([
                Constraint::Fill(1),
                Constraint::Length((body.width / 3).clamp(22, 45)),
            ])
            .areas(body);
            (l, Some(p))
        } else {
            (body, None)
        };
        let title = match self.view {
            View::ClearCache => "Очистить кэш аккаунта?",
            View::Login => "Вход в Navidrome",
            View::Help => "Клавиши и мышь",
            View::Library => "Медиатека",
            View::Artists => "Исполнители",
            View::Albums => "Альбомы",
            View::Songs => "Треки",
            View::Playlists => "Плейлисты",
            View::Queue => "Очередь",
            View::Wave => "Волна и миксы",
            View::Moods => "Выберите настроение",
            View::Genres => "Выберите жанр",
            View::Settings => "Настройки",
            View::Muse => "AudioMuse-AI",
            View::Protocols => "Вывод обложек",
            View::Lyrics => "Текст песни · l сменить язык",
            View::Wired => unreachable!(),
            View::Actions => "Действия",
        };
        let len = self.len(a);
        self.cursor = self.cursor.min(len.saturating_sub(1));
        let mut border = frame(title, accent);
        if len > 0 {
            border = border.title_bottom(
                Line::from(format!(" {} / {} ", self.cursor + 1, len)).right_aligned(),
            );
        }
        let inside = border.inner(list);
        f.render_widget(border, list);
        self.list_rect = inside;
        self.visible = usize::from(inside.height).max(1);
        self.offset = self
            .offset
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(self.visible))
            .min(len.saturating_sub(self.visible));
        if len == 0 {
            let empty = if a.busy || a.wave_loading {
                "Загрузка…"
            } else {
                match self.view {
                    View::Queue => "Очередь пуста. Откройте трек в медиатеке.",
                    View::Songs => "Треков нет. Нажмите / для поиска.",
                    View::Playlists => "Плейлистов нет. Создайте из подборки через «Действия».",
                    _ => "Список пуст",
                }
            };
            f.render_widget(
                Paragraph::new(empty)
                    .wrap(Wrap { trim: true })
                    .style(Style::new().fg(MUTED)),
                inside,
            );
        }
        let active_lyric = if self.view == View::Lyrics
            && a.player.is_some()
            && self
                .seed
                .as_ref()
                .zip(a.queue_index.and_then(|i| a.queue.get(i)))
                .is_some_and(|(x, y)| x.id == y.id)
        {
            a.lyrics
                .get(a.lyrics_index)
                .and_then(|l| l.active_line((a.position * 1000.0) as u64))
        } else {
            None
        };
        for (y, i) in (self.offset..len).take(inside.height as usize).enumerate() {
            let row = Rect::new(inside.x, inside.y + y as u16, inside.width, 1);
            let (prefix, style) = if i == self.cursor {
                (" › ", Style::new().bg(accent).fg(Color::Black).bold())
            } else if active_lyric == Some(i) {
                (" ♪ ", Style::new().fg(accent))
            } else {
                ("   ", Style::new())
            };
            f.render_widget(
                Paragraph::new(format!("{prefix}{}", self.row(i, a))).style(style),
                row,
            );
            self.hits.push((row, Hit::Row(i)));
        }
        if let Some(panel) = panel {
            let b = frame("Обложка", EDGE);
            let inner = b.inner(panel);
            f.render_widget(b, panel);
            let [picture, caption] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(3)]).areas(inner);
            let s = self
                .highlighted(a)
                .or(self.seed.as_ref())
                .or(a.selected.as_ref());
            let (id, album, artist) = if self.view == View::Albums {
                a.albums
                    .get(self.cursor)
                    .map(|v| (v.cover_art.as_deref(), v.name.as_str(), v.artist.as_str()))
                    .unwrap_or((None, "", ""))
            } else {
                s.map(|v| {
                    (
                        v.cover_art.as_deref().or_else(|| {
                            a.selected
                                .as_ref()
                                .filter(|x| x.id == v.id)?
                                .cover_art
                                .as_deref()
                        }),
                        v.album.as_str(),
                        v.artist.as_str(),
                    )
                })
                .unwrap_or((None, "", ""))
            };
            self.art.render(f, picture, a, id);
            f.render_widget(
                Paragraph::new(vec![
                    Line::styled(clean(album), Style::new().fg(accent).bold()),
                    Line::styled(clean(artist), Style::new().fg(MUTED)),
                ])
                .wrap(Wrap { trim: true }),
                caption,
            );
        }
    }
    fn draw_editor(&mut self, f: &mut Frame, accent: Color) {
        self.hits.clear();
        let ed = self.editor.as_ref().unwrap();
        let area = f.area();
        let width = area.width.min(68) - 2;
        let height = 5;
        let area = Rect::new(
            (area.width - width) / 2,
            (area.height - height) / 2,
            width,
            height,
        );
        f.render_widget(Clear, area);
        let b = frame(ed.field.label(), accent);
        let inner = b.inner(area);
        f.render_widget(b, area);
        let left = ed.display(&ed.value[..ed.cursor]);
        let tail = ed.display(&ed.value[ed.cursor..]);
        let mut visible = left.as_str();
        let max = usize::from(inner.width.saturating_sub(1));
        let mut w = UnicodeWidthStr::width(visible);
        while w > max {
            let c = visible.chars().next().unwrap();
            visible = &visible[c.len_utf8()..];
            w = UnicodeWidthStr::width(visible);
        }
        f.render_widget(
            Paragraph::new(format!("{visible}{tail}"))
                .style(Style::new().add_modifier(Modifier::UNDERLINED)),
            Rect::new(inner.x, inner.y, inner.width, 1),
        );
        f.set_cursor_position((inner.x + w as u16, inner.y));
        let mut buttons = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
        self.button(
            f,
            &mut buttons,
            " Enter · OK ",
            Hit::Confirm,
            Style::new().bg(accent).fg(Color::Black),
        );
        self.button(
            f,
            &mut buttons,
            " Esc · Отмена ",
            Hit::Cancel,
            Style::new().fg(MUTED),
        );
    }
}
fn frame(title: &str, color: Color) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(EDGE))
        .title(Line::styled(
            format!(" {title} "),
            Style::new().fg(color).bold(),
        ))
}
