use crate::theme;
use egui::{
    Color32, Event, FontFamily, FontId, Id, ImeEvent, Key, Pos2, Rect, Sense, Stroke, TextFormat,
    Ui, Vec2,
    text::{CCursor, LayoutJob},
};
use fed_config::Settings;
use fed_core::{Document, Selection};
use fed_language::{Language, syntax::Token};
use std::{ops::Range, sync::Arc};

#[derive(Default)]
pub struct EditorView {
    pub top: f32,
    pub left: f32,
    pub visible_bytes: Range<usize>,
    pub focus: bool,
    pub reveal: bool,
    preferred_column: Option<usize>,
    composition: String,
    max_width: f32,
    bracket_key: (u64, usize),
    brackets: Option<(usize, usize)>,
}

impl EditorView {
    pub fn focused() -> Self {
        Self {
            focus: true,
            ..Default::default()
        }
    }
}

struct LineLayout {
    galley: Arc<egui::Galley>,
    display_columns: Vec<usize>,
}

fn color(token: Token) -> Color32 {
    match token {
        Token::Comment => Color32::from_rgb(111, 133, 153),
        Token::String => Color32::from_rgb(165, 205, 159),
        Token::Number => Color32::from_rgb(225, 180, 135),
        Token::Keyword => Color32::from_rgb(183, 157, 239),
        Token::Type => Color32::from_rgb(122, 202, 207),
        Token::Function => Color32::from_rgb(141, 181, 244),
        Token::Other => theme::TEXT,
    }
}

pub fn code_font(settings: &Settings) -> FontId {
    FontId::new(
        settings.font_size,
        if settings.font_family == "Bundled Mono" {
            FontFamily::Monospace
        } else {
            FontFamily::Name("custom-editor".into())
        },
    )
}

fn layout(
    ui: &Ui,
    text: &str,
    byte_start: usize,
    spans: &[(Range<usize>, Token)],
    settings: &Settings,
    width: f32,
) -> LineLayout {
    let font = code_font(settings);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.break_anywhere = true;
    job.break_on_newline = false;
    let mut columns = Vec::with_capacity(text.chars().count() + 1);
    let mut display = 0;
    let relevant: Vec<_> = spans
        .iter()
        .filter(|(r, _)| r.end > byte_start && r.start < byte_start + text.len())
        .collect();
    let mut run = String::new();
    let mut last_color = theme::TEXT;
    for (byte, c) in text.char_indices() {
        columns.push(display);
        let token = relevant
            .iter()
            .rev()
            .find(|(r, _)| r.contains(&(byte_start + byte)))
            .map_or(Token::Other, |(_, t)| *t);
        let next_color = color(token);
        if next_color != last_color && !run.is_empty() {
            job.append(
                &run,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: last_color,
                    ..Default::default()
                },
            );
            run.clear();
        }
        last_color = next_color;
        if c == '\t' {
            let n = settings.tab_width - display % settings.tab_width;
            run.push_str(&" ".repeat(n));
            display += n;
        } else {
            run.push(c);
            display += 1;
        }
    }
    columns.push(display);
    job.append(
        &run,
        0.0,
        TextFormat {
            font_id: font,
            color: last_color,
            ..Default::default()
        },
    );
    LineLayout {
        galley: ui.fonts_mut(|f| f.layout_job(job)),
        display_columns: columns,
    }
}

/// Use the editor's syntax colors and tab stops for read-only code views.
pub fn preview_line(
    ui: &Ui,
    text: &str,
    byte_start: usize,
    spans: &[(Range<usize>, Token)],
    settings: &Settings,
) -> Arc<egui::Galley> {
    let start = spans.partition_point(|(range, _)| range.start < byte_start + text.len());
    layout(
        ui,
        text,
        byte_start,
        &spans[..start],
        settings,
        f32::INFINITY,
    )
    .galley
}

fn word_cursor(doc: &Document, forward: bool) -> usize {
    let mut pos = doc.selection.head;
    let classify = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    if forward {
        if pos == doc.len() {
            return pos;
        }
        let kind = classify(doc.rope().char(pos));
        while pos < doc.len() && classify(doc.rope().char(pos)) == kind {
            pos += 1;
        }
        while pos < doc.len() && doc.rope().char(pos).is_whitespace() {
            pos += 1;
        }
    } else {
        while pos > 0 && doc.rope().char(pos - 1).is_whitespace() {
            pos -= 1;
        }
        if pos > 0 {
            let kind = classify(doc.rope().char(pos - 1));
            while pos > 0 && classify(doc.rope().char(pos - 1)) == kind {
                pos -= 1;
            }
        }
    }
    pos
}

fn input(
    ui: &Ui,
    doc: &mut Document,
    view: &mut EditorView,
    settings: &Settings,
    language: Language,
) {
    for event in ui.input(|i| i.events.clone()) {
        match event {
            Event::Copy | Event::Cut => {
                let range = if doc.selection.is_empty() {
                    let line = doc.position(doc.selection.head).0;
                    doc.rope().line_to_char(line)..if line + 1 < doc.line_count() {
                        doc.rope().line_to_char(line + 1)
                    } else {
                        doc.len()
                    }
                } else {
                    doc.selection.range()
                };
                ui.ctx()
                    .copy_text(doc.rope().slice(range.clone()).to_string());
                if matches!(event, Event::Cut) {
                    doc.replace(range, "");
                }
            }
            Event::Paste(text) => {
                doc.paste(&text);
                view.reveal = true;
            }
            Event::Text(text) if view.composition.is_empty() => {
                doc.type_text(&text, true);
                view.reveal = true;
                view.preferred_column = None;
            }
            Event::Ime(ImeEvent::Preedit { text, .. }) => view.composition = text,
            Event::Ime(ImeEvent::Commit(text)) => {
                view.composition.clear();
                doc.insert(&text);
                view.reveal = true;
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let (line, col) = doc.position(doc.selection.head);
                let command = m.command;
                let mut target = None;
                let mut vertical = false;
                match key {
                    Key::A if command => {
                        doc.selection = Selection {
                            anchor: 0,
                            head: doc.len(),
                        }
                    }
                    Key::Z if command => {
                        if m.shift {
                            doc.redo()
                        } else {
                            doc.undo()
                        }
                    }
                    Key::Y if command => doc.redo(),
                    Key::D if command => doc.duplicate_lines(),
                    Key::Slash if command => {
                        if let Some(prefix) = language.comment() {
                            doc.toggle_comment(prefix);
                        }
                    }
                    Key::ArrowUp | Key::ArrowDown if m.alt => {
                        if m.shift {
                            doc.duplicate_lines()
                        } else {
                            doc.move_lines(key == Key::ArrowDown)
                        }
                    }
                    Key::ArrowLeft => {
                        target = Some(if command {
                            word_cursor(doc, false)
                        } else if !m.shift && !doc.selection.is_empty() {
                            doc.selection.range().start
                        } else {
                            doc.previous_grapheme(doc.selection.head)
                        })
                    }
                    Key::ArrowRight => {
                        target = Some(if command {
                            word_cursor(doc, true)
                        } else if !m.shift && !doc.selection.is_empty() {
                            doc.selection.range().end
                        } else {
                            doc.next_grapheme(doc.selection.head)
                        })
                    }
                    Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                        let col = *view.preferred_column.get_or_insert(col);
                        let jump = if matches!(key, Key::PageUp | Key::PageDown) {
                            20
                        } else {
                            1
                        };
                        let line = if matches!(key, Key::ArrowUp | Key::PageUp) {
                            line.saturating_sub(jump)
                        } else {
                            (line + jump).min(doc.line_count() - 1)
                        };
                        target = Some(doc.index(line, col));
                        vertical = true;
                    }
                    Key::Home => target = Some(if command { 0 } else { doc.index(line, 0) }),
                    Key::End => {
                        target = Some(if command {
                            doc.len()
                        } else {
                            doc.index(line, usize::MAX)
                        })
                    }
                    Key::Backspace => {
                        if command && doc.selection.is_empty() {
                            doc.selection.anchor = word_cursor(doc, false);
                        }
                        doc.backspace();
                    }
                    Key::Delete => {
                        if command && doc.selection.is_empty() {
                            doc.selection.anchor = word_cursor(doc, true);
                        }
                        doc.delete_forward();
                    }
                    Key::Enter => doc.newline(settings.tab_width, settings.insert_spaces),
                    Key::Tab => doc.indent(settings.tab_width, settings.insert_spaces, m.shift),
                    Key::Escape => {
                        doc.set_cursor(doc.selection.head, false);
                        view.composition.clear();
                    }
                    _ => continue,
                }
                if let Some(target) = target {
                    doc.set_cursor(target, m.shift);
                }
                if !vertical {
                    view.preferred_column = None;
                }
                view.reveal = true;
            }
            _ => {}
        }
    }
}

/// Paints only the visible logical lines. Rope text is never flattened into a TextEdit buffer.
pub fn show(
    ui: &mut Ui,
    id: Id,
    doc: &mut Document,
    view: &mut EditorView,
    settings: &Settings,
    language: Language,
    spans: &[(Range<usize>, Token)],
) {
    let palette = theme::palette(settings);
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    if view.focus {
        response.request_focus();
        view.focus = false;
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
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
    let height = settings.font_size * 1.65;
    let gutter = if settings.line_numbers {
        48.0 + (doc.line_count().max(100) as f32).log10().floor() * 4.0
    } else {
        16.0
    };
    let text_rect = Rect::from_min_max(
        rect.min + egui::vec2(gutter, 10.0),
        rect.max - egui::vec2(12.0, 8.0),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        let delta = ui.input(|i| i.smooth_scroll_delta);
        view.top = (view.top - delta.y).max(0.0);
        view.left = (view.left - delta.x).max(0.0);
    }
    if response.has_focus() {
        input(ui, doc, view, settings, language);
    }
    let (cursor_line, cursor_col) = doc.position(doc.selection.head);
    let reveal = view.reveal;
    if reveal {
        let y = cursor_line as f32 * height;
        if y < view.top {
            view.top = y;
        }
        if y + height > view.top + text_rect.height() {
            view.top = (y + height - text_rect.height()).max(0.0);
        }
        view.reveal = false;
    }
    view.top = view
        .top
        .min((doc.line_count() as f32 * height - text_rect.height() + height * 3.0).max(0.0));
    let start = (view.top / height).floor() as usize;
    let end = (start + (text_rect.height() / height).ceil() as usize + 2).min(doc.line_count());
    let start = start.min(doc.line_count() - 1);
    view.visible_bytes = doc.rope().line_to_byte(start)..if end < doc.line_count() {
        doc.rope().line_to_byte(end)
    } else {
        doc.rope().len_bytes()
    };
    let pointer = response.interact_pointer_pos();
    let pointer_line = pointer.map(|p| {
        (((p.y - text_rect.top() + view.top) / height)
            .floor()
            .max(0.0) as usize)
            .min(doc.line_count() - 1)
    });
    let selection = doc.selection.range();
    if view.bracket_key != (doc.revision(), doc.selection.head) {
        view.bracket_key = (doc.revision(), doc.selection.head);
        view.brackets = doc.matching_bracket();
    }
    let text_painter = ui.painter_at(text_rect);
    for line in start..end {
        let y = text_rect.top() + line as f32 * height - view.top;
        let text = doc.line(line);
        let line_start = doc.rope().line_to_char(line);
        let layout = layout(
            ui,
            &text,
            doc.rope().line_to_byte(line),
            spans,
            settings,
            f32::INFINITY,
        );
        view.max_width = view.max_width.max(layout.galley.size().x + 64.0);
        if line == cursor_line && reveal {
            let caret_x = layout
                .galley
                .pos_from_cursor(CCursor::new(
                    layout.display_columns[cursor_col.min(layout.display_columns.len() - 1)],
                ))
                .min
                .x;
            if caret_x < view.left {
                view.left = caret_x;
            }
            if caret_x + 20.0 > view.left + text_rect.width() {
                view.left = (caret_x + 20.0 - text_rect.width()).max(0.0);
            }
        }
        let origin = Pos2::new(text_rect.left() - view.left, y);
        if line == cursor_line {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left(), y - 1.0),
                    Vec2::new(rect.width() - 10.0, height),
                ),
                0.0,
                palette.current_line,
            );
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(2.0, height)),
                0.0,
                Color32::from_rgb(settings.accent[0], settings.accent[1], settings.accent[2]),
            );
        }
        let position = |column: usize| {
            layout
                .galley
                .pos_from_cursor(CCursor::new(
                    layout.display_columns[column.min(layout.display_columns.len() - 1)],
                ))
                .min
        };
        let length = layout.display_columns.len() - 1;
        let line_end = line_start + length;
        if selection.start <= line_end && selection.end > line_start && !selection.is_empty() {
            let a = selection.start.saturating_sub(line_start).min(length);
            let b = selection.end.saturating_sub(line_start).min(length);
            let x1 = origin.x + position(a).x;
            let x2 = if selection.end > line_end {
                origin.x + layout.galley.size().x + 8.0
            } else {
                origin.x + position(b).x
            };
            text_painter.rect_filled(
                Rect::from_min_max(Pos2::new(x1, y), Pos2::new(x2.max(x1 + 2.0), y + height)),
                2.0,
                palette.selection,
            );
        }
        if settings.line_numbers {
            painter.text(
                Pos2::new(text_rect.left() - 17.0, y + 1.0),
                egui::Align2::RIGHT_TOP,
                format!("{}", line + 1),
                FontId::monospace(settings.font_size - 2.0),
                if line == cursor_line {
                    theme::TEXT
                } else {
                    theme::MUTED
                },
            );
        }
        text_painter.galley(origin, layout.galley.clone(), theme::TEXT);
        if let Some((a, b)) = view.brackets {
            for at in [a, b] {
                if at >= line_start && at < line_end {
                    let p = origin + position(at - line_start).to_vec2();
                    let next = origin + position(at - line_start + 1).to_vec2();
                    text_painter.rect_stroke(
                        Rect::from_min_max(p, Pos2::new(next.x.max(p.x + 5.0), p.y + height)),
                        2.0,
                        Stroke::new(1.0, theme::MUTED),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        if line == cursor_line && response.has_focus() {
            let caret = origin + position(cursor_col).to_vec2();
            text_painter.line_segment(
                [caret, caret + egui::vec2(0.0, height - 2.0)],
                Stroke::new(
                    1.5,
                    Color32::from_rgb(settings.accent[0], settings.accent[1], settings.accent[2]),
                ),
            );
            if !view.composition.is_empty() {
                text_painter.text(
                    caret,
                    egui::Align2::LEFT_TOP,
                    &view.composition,
                    FontId::monospace(settings.font_size),
                    theme::TEXT,
                );
            }
            ui.ctx().output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect: text_rect,
                    cursor_rect: Rect::from_min_size(caret, egui::vec2(1.0, height)),
                    should_interrupt_composition: false,
                })
            });
        }
        let pressed = response.hovered() && ui.input(|i| i.pointer.primary_pressed());
        if pointer_line == Some(line)
            && (pressed
                || response.clicked()
                || response.dragged()
                || response.drag_started()
                || response.double_clicked())
            && let Some(pointer) = pointer
        {
            let display = layout.galley.cursor_from_pos(pointer - origin).index.0;
            let col = layout
                .display_columns
                .partition_point(|c| *c <= display)
                .saturating_sub(1);
            let at = doc.index(line, col);
            let extend = (!pressed && response.dragged()) || ui.input(|i| i.modifiers.shift);
            doc.set_cursor(at, extend);
            if response.double_clicked() {
                doc.selection.anchor = word_cursor(doc, false);
                doc.selection.head = word_cursor(doc, true);
            }
            view.preferred_column = None;
        }
    }
    let total = doc.line_count() as f32 * height;
    if total > text_rect.height() {
        let track = Rect::from_min_max(
            rect.right_top() - egui::vec2(9.0, -8.0),
            rect.right_bottom() - egui::vec2(2.0, 8.0),
        );
        let thumb_height = (text_rect.height() / total * track.height())
            .max(24.0)
            .min(track.height());
        let thumb = Rect::from_min_size(
            track.min + egui::vec2(0.0, view.top / total * track.height()),
            egui::vec2(7.0, thumb_height),
        );
        painter.rect_filled(thumb, 4.0, palette.scrollbar);
        let drag = ui.interact(track, id.with("scrollbar"), Sense::click_and_drag());
        if (drag.dragged() || drag.clicked())
            && let Some(pointer) = drag.interact_pointer_pos()
        {
            view.top =
                ((pointer.y - track.top() - thumb_height / 2.0) / track.height() * total).max(0.0);
        }
    }
    if view.max_width > text_rect.width() {
        let track = Rect::from_min_max(
            Pos2::new(text_rect.left(), rect.bottom() - 7.0),
            Pos2::new(text_rect.right(), rect.bottom() - 2.0),
        );
        let thumb_width = (text_rect.width() / view.max_width * track.width()).max(20.0);
        let thumb = Rect::from_min_size(
            track.min + egui::vec2(view.left / view.max_width * track.width(), 0.0),
            egui::vec2(thumb_width, 5.0),
        );
        painter.rect_filled(thumb, 3.0, theme::BORDER);
        let drag = ui.interact(track, id.with("horizontal"), Sense::click_and_drag());
        if (drag.dragged() || drag.clicked())
            && let Some(pointer) = drag.interact_pointer_pos()
        {
            view.left = ((pointer.x - track.left() - thumb_width / 2.0) / track.width()
                * view.max_width)
                .clamp(0.0, (view.max_width - text_rect.width()).max(0.0));
        }
    }
    response.context_menu(|ui| {
        if ui.button("Undo     Ctrl / Cmd Z").clicked() {
            doc.undo();
            ui.close();
        }
        if ui.button("Redo     Ctrl / Cmd Shift Z").clicked() {
            doc.redo();
            ui.close();
        }
        if ui.button("Select all").clicked() {
            doc.selection = Selection {
                anchor: 0,
                head: doc.len(),
            };
            ui.close();
        }
        if ui.button("Duplicate line").clicked() {
            doc.duplicate_lines();
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(ctx: &egui::Context, doc: &mut Document, view: &mut EditorView, events: Vec<Event>) {
        let raw = egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 600.0))),
            ..Default::default()
        };
        let _ = ctx.run_ui(raw, |ui| {
            show(
                ui,
                Id::new("test-editor"),
                doc,
                view,
                &Settings::default(),
                Language::Rust,
                &[],
            )
        });
    }
    #[test]
    fn native_input_edits_rope_and_undo_restores_it() {
        let ctx = egui::Context::default();
        let mut doc = Document::new("fn main() {}");
        let mut view = EditorView::focused();
        frame(&ctx, &mut doc, &mut view, vec![]);
        frame(
            &ctx,
            &mut doc,
            &mut view,
            vec![Event::Text("// é🌍".into())],
        );
        assert_eq!(doc.rope().to_string(), "// é🌍fn main() {}");
        frame(
            &ctx,
            &mut doc,
            &mut view,
            vec![Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert_eq!(doc.rope().to_string(), "fn main() {}");
    }
    #[test]
    fn large_document_only_exposes_visible_bytes() {
        let ctx = egui::Context::default();
        let mut doc = Document::new(&"line\n".repeat(100_000));
        let mut view = EditorView::focused();
        frame(&ctx, &mut doc, &mut view, vec![]);
        assert!(view.visible_bytes.end < 1000);
        view.top = 20_000.0;
        frame(&ctx, &mut doc, &mut view, vec![]);
        assert!(view.visible_bytes.start > 1000);
        assert!(view.visible_bytes.end - view.visible_bytes.start < 1000);
    }
}
