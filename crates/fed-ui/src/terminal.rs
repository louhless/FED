use crate::theme;
use egui::{Color32, Event, FontId, Id, Key, Rect, Sense, Ui};
use fed_terminal::Terminal;

fn color(value: vt_color::Color, default: Color32) -> Color32 {
    value.to_egui(default)
}

// Keep vt100-specific color handling inside a tiny adapter, without exposing it to the app.
mod vt_color {
    use egui::Color32;
    pub enum Color {
        Default,
        Indexed(u8),
        Rgb(u8, u8, u8),
    }
    impl Color {
        pub fn to_egui(&self, default: Color32) -> Color32 {
            const ANSI: [[u8; 3]; 16] = [
                [25, 29, 39],
                [230, 120, 125],
                [159, 202, 154],
                [224, 196, 139],
                [139, 172, 239],
                [184, 154, 224],
                [126, 198, 203],
                [213, 219, 233],
                [107, 120, 143],
                [245, 146, 150],
                [181, 220, 174],
                [240, 214, 157],
                [163, 192, 255],
                [205, 179, 244],
                [152, 222, 226],
                [244, 247, 255],
            ];
            match *self {
                Self::Default => default,
                Self::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
                Self::Indexed(i) if i < 16 => {
                    let [r, g, b] = ANSI[i as usize];
                    Color32::from_rgb(r, g, b)
                }
                Self::Indexed(i) if i >= 232 => {
                    let v = 8 + (i - 232) * 10;
                    Color32::from_gray(v)
                }
                Self::Indexed(i) => {
                    let i = i - 16;
                    let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                    Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
                }
            }
        }
    }
}

pub fn show(ui: &mut Ui, id: Id, terminal: &mut Terminal, font_size: f32, focus: bool) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() || focus {
        response.request_focus();
    }
    let font = FontId::monospace(font_size);
    let width = ui.fonts_mut(|f| f.glyph_width(&font, 'M'));
    let height = font_size * 1.4;
    let rows = (rect.height() / height).floor().max(2.0) as u16;
    let cols = (rect.width() / width).floor().max(10.0) as u16;
    terminal.resize(rows, cols);
    if response.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        if delta.abs() > 0.5 {
            terminal.scroll((delta / height).round() as i32);
        }
    }
    let screen = terminal.screen();
    let background = ui.visuals().extreme_bg_color;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, background);
    for row in 0..rows.min(200) {
        for col in 0..cols.min(500) {
            if let Some(cell) = screen.cell(row, col) {
                let convert = |value| match value {
                    fed_terminal::Color::Default => vt_color::Color::Default,
                    fed_terminal::Color::Idx(i) => vt_color::Color::Indexed(i),
                    fed_terminal::Color::Rgb(r, g, b) => vt_color::Color::Rgb(r, g, b),
                };
                let fg = color(convert(cell.fgcolor()), theme::TEXT);
                let bg = color(convert(cell.bgcolor()), background);
                let pos = rect.min + egui::vec2(col as f32 * width, row as f32 * height);
                if bg != background {
                    painter.rect_filled(
                        Rect::from_min_size(pos, egui::vec2(width, height)),
                        0.0,
                        bg,
                    );
                }
                if !cell.is_wide_continuation() {
                    painter.text(
                        pos,
                        egui::Align2::LEFT_TOP,
                        cell.contents(),
                        font.clone(),
                        fg,
                    );
                }
            }
        }
    }
    if response.has_focus() {
        let (row, col) = screen.cursor_position();
        if !screen.hide_cursor() && screen.scrollback() == 0 {
            painter.rect_stroke(
                Rect::from_min_size(
                    rect.min + egui::vec2(col as f32 * width, row as f32 * height),
                    egui::vec2(width, height),
                ),
                0.0,
                egui::Stroke::new(1.0, theme::TEXT),
                egui::StrokeKind::Inside,
            );
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        for event in ui.input(|i| i.events.clone()) {
            let data = match event {
                Event::Text(text) => Some(text.into_bytes()),
                Event::Paste(text) => {
                    Some(text.replace("\r\n", "\n").replace('\n', "\r").into_bytes())
                }
                Event::Copy => {
                    if cfg!(target_os = "macos") || ui.input(|i| i.modifiers.shift) {
                        ui.ctx().copy_text(screen.contents());
                        None
                    } else {
                        Some(vec![3])
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let sequence = match key {
                        Key::Enter => "\r",
                        Key::Backspace => "\x7f",
                        Key::Tab => {
                            if modifiers.shift {
                                "\x1b[Z"
                            } else {
                                "\t"
                            }
                        }
                        Key::Escape => "\x1b",
                        Key::ArrowUp => {
                            if screen.application_cursor() {
                                "\x1bOA"
                            } else {
                                "\x1b[A"
                            }
                        }
                        Key::ArrowDown => {
                            if screen.application_cursor() {
                                "\x1bOB"
                            } else {
                                "\x1b[B"
                            }
                        }
                        Key::ArrowRight => {
                            if screen.application_cursor() {
                                "\x1bOC"
                            } else {
                                "\x1b[C"
                            }
                        }
                        Key::ArrowLeft => {
                            if screen.application_cursor() {
                                "\x1bOD"
                            } else {
                                "\x1b[D"
                            }
                        }
                        Key::Home => "\x1b[H",
                        Key::End => "\x1b[F",
                        Key::Delete => "\x1b[3~",
                        Key::PageUp => "\x1b[5~",
                        Key::PageDown => "\x1b[6~",
                        Key::C if modifiers.ctrl => "\x03",
                        Key::D if modifiers.ctrl => "\x04",
                        Key::L if modifiers.ctrl => "\x0c",
                        Key::Z if modifiers.ctrl => "\x1a",
                        _ => "",
                    };
                    if sequence.is_empty() {
                        None
                    } else {
                        Some(sequence.as_bytes().to_vec())
                    }
                }
                _ => None,
            };
            if let Some(data) = data {
                terminal.reset_scroll();
                terminal.write(data);
            }
        }
    }
}
