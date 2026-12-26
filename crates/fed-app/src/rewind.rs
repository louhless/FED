//! A read-only comparison. Only Restore changes the original document.
use super::*;
use egui::{Align2, FontId, Sense, Stroke, pos2, vec2};
use fed_language::syntax::Syntax;
use ropey::Rope;
use similar::DiffTag;

const RED: Color32 = Color32::from_rgb(244, 153, 138);
const GREEN: Color32 = Color32::from_rgb(144, 212, 169);

pub(super) struct Rewind {
    pub id: u64,
    revision: u64,
    index: usize,
    pending: Option<mpsc::Receiver<(usize, Comparison)>>,
    ready: Option<Comparison>,
    horizontal: f32,
}

struct Row {
    lines: [Option<usize>; 2],
    changed: bool,
}

#[derive(Default)]
struct Comparison {
    rows: Vec<Row>,
    counts: [usize; 2],
    spans: [Vec<(Range<usize>, Token)>; 2],
    longest: usize,
    limited: bool,
}

impl Comparison {
    fn build(text: [Rope; 2], language: Language, tab_width: usize) -> Self {
        let mut result = Self::default();
        // Bound both the token buffers and the row index for very large files.
        if text
            .iter()
            .any(|t| t.len_bytes() > 2 * 1024 * 1024 || t.len_lines() > 50_000)
        {
            result.limited = true;
            return result;
        }
        // Use Ropey's line boundaries for both alignment and painting, including
        // standalone CR and Unicode line separators. Keep terminators in the diff.
        let [old, new] = text.each_ref().map(|rope| {
            rope.lines()
                .filter(|line| line.len_bytes() != 0)
                .collect::<Vec<_>>()
        });
        let diff = similar::capture_diff_slices_deadline(
            similar::Algorithm::Myers,
            &old,
            &new,
            Some(Instant::now() + Duration::from_millis(150)),
        );
        for op in diff {
            let (kind, mut old, mut new) = op.as_tag_tuple();
            let changed = kind != DiffTag::Equal;
            if changed {
                result.counts[0] += old.len();
                result.counts[1] += new.len();
            }
            while !old.is_empty() || !new.is_empty() {
                result.rows.push(Row {
                    lines: [old.next(), new.next()],
                    changed,
                });
            }
        }
        for (i, source) in text.iter().enumerate() {
            result.longest = result.longest.max(
                source
                    .lines()
                    .map(|line| {
                        line.chars()
                            .take(2048)
                            .map(|c| if c == '\t' { tab_width } else { 1 })
                            .sum()
                    })
                    .max()
                    .unwrap_or(0),
            );
            if source.len_bytes() <= 64 * 1024
                && let Ok(Some(mut syntax)) = Syntax::new(language)
            {
                syntax.update(text[i].clone());
                result.spans[i] = syntax.spans(0..source.len_bytes());
            }
        }
        result
    }
}

impl Rewind {
    pub(super) fn loaded(&self) -> bool {
        self.ready.is_some()
    }

    fn poll(&mut self, tab: &Tab, ctx: &egui::Context, tab_width: usize) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((index, diff)) if index == self.index => self.ready = Some(diff),
                Ok(_) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.ready = Some(Comparison {
                        limited: true,
                        ..Default::default()
                    });
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
            self.pending = None;
        }
        if self.ready.is_some() {
            return;
        }
        let index = self.index;
        let texts = [
            tab.doc.rope().clone(),
            tab.doc.history_text(index).unwrap().clone(),
        ];
        let language = tab.language;
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        // One in-flight comparison. While dragging, skip intermediate requests.
        self.pending = Some(rx);
        if std::thread::Builder::new()
            .name("fed-rewind".into())
            .spawn(move || {
                let _ = tx.send((index, Comparison::build(texts, language, tab_width)));
                ctx.request_repaint();
            })
            .is_err()
        {
            self.pending = None;
            self.ready = Some(Comparison {
                limited: true,
                ..Default::default()
            });
        }
    }
}

impl Fed {
    pub(super) fn open_rewind(&mut self) {
        let Some(i) = self.active_index() else {
            self.log("Open a file or try Rewind in a scratch tab.");
            return;
        };
        let tab = &self.tabs[i];
        let Some(index) = tab.doc.history_len().checked_sub(1) else {
            self.log("No edits yet in this tab.");
            return;
        };
        self.rewind = Some(Rewind {
            id: tab.id,
            revision: tab.doc.revision(),
            index,
            pending: None,
            ready: None,
            horizontal: 0.0,
        });
        self.jobs.ctx.request_repaint();
    }

    pub(super) fn rewind_demo(&mut self, steps: usize) {
        self.new_document();
        let tab = self.tabs.last_mut().unwrap();
        tab.title = "slug.rs".into();
        tab.language = Language::Rust;
        tab.syntax = Service::new(tab.language, self.jobs.ctx.clone());
        tab.doc = demo_document();
        let index = tab.doc.history_len().saturating_sub(steps);
        self.open_rewind();
        self.rewind.as_mut().unwrap().index = index;
    }

    pub(super) fn rewind_view(&mut self, ui: &mut Ui) {
        let Some(mut history) = self.rewind.take() else {
            return;
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == history.id) else {
            return;
        };
        if tab.doc.revision() != history.revision || tab.id != self.focused_document {
            self.log("Rewind closed because the active document changed.");
            return;
        }
        let ctx = ui.ctx().clone();
        let palette = theme::palette(&self.settings);
        let [r, g, b] = self.settings.accent;
        let accent = Color32::from_rgb(r, g, b);
        let last = tab.doc.history_len() - 1;
        let saved = tab.doc.saved_history_index();
        let before = history.index;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut restore = false;
        let mut copy = false;
        ctx.input(|i| {
            if i.key_pressed(Key::ArrowLeft) {
                history.index = history.index.saturating_sub(1);
            }
            if i.key_pressed(Key::ArrowRight) {
                history.index = (history.index + 1).min(last);
            }
            if i.key_pressed(Key::Home) {
                history.index = 0;
            }
            if i.key_pressed(Key::End) {
                history.index = last;
            }
        });
        let frame = egui::Frame::new()
            .fill(palette.surface)
            .inner_margin(egui::Margin::symmetric(22, 12));
        egui::Panel::top("history-header")
            .frame(frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(26., 26.), Sense::hover());
                    for offset in [0., 11.] {
                        let p = rect.left_center() + vec2(offset, 0.);
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![p, p + vec2(10., -7.), p + vec2(10., 7.)],
                            accent,
                            Stroke::NONE,
                        ));
                    }
                    ui.label(RichText::new("FED").size(18.).strong().color(accent));
                    ui.label(RichText::new("Rewind").size(18.).strong());
                    ui.separator();
                    ui.label(
                        RichText::new(tab.title.chars().take(20).collect::<String>())
                            .monospace()
                            .size(13.)
                            .color(theme::MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ink = if accent.intensity() > 0.5 {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        };
                        let ready = history.ready.is_some() && before == history.index;
                        restore = ui
                            .add_enabled(
                                ready && !tab.saving,
                                egui::Button::new(RichText::new("Restore").color(ink)).fill(accent),
                            )
                            .on_hover_text("Replace the current text. Undo brings it back.")
                            .clicked();
                        copy = ui
                            .button("Open as copy")
                            .on_hover_text("Keep both versions in separate tabs")
                            .clicked();
                        cancel |= ui.button("Cancel").on_hover_text("Esc").clicked();
                    });
                });
            });
        egui::Panel::bottom("history-timeline")
            .frame(frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(history.index > 0, egui::Button::new("Older"))
                        .clicked()
                    {
                        history.index -= 1;
                    }
                    if ui
                        .add_enabled(history.index < last, egui::Button::new("Newer"))
                        .clicked()
                    {
                        history.index += 1;
                    }
                    let n = last + 1 - history.index;
                    ui.label(
                        RichText::new(format!("{n} edit{} ago", if n == 1 { "" } else { "s" }))
                            .color(accent)
                            .strong()
                            .size(15.),
                    );
                    if let Some(index) = saved
                        && ui
                            .selectable_label(index == history.index, "Last saved")
                            .clicked()
                    {
                        history.index = index;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("Arrow keys to step      Esc to cancel")
                                .color(theme::MUTED)
                                .size(12.),
                        );
                    });
                });
                timeline(ui, &mut history.index, last, saved, accent);
            });
        if before != history.index {
            history.ready = None;
            history.horizontal = 0.;
        }
        let reset_scroll = history.ready.is_none();
        history.poll(tab, &ctx, self.settings.tab_width);
        if reset_scroll && history.ready.is_some() {
            ctx.request_repaint();
        }
        let target = tab.doc.history_text(history.index).unwrap();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.background))
            .show(ui, |ui| {
                if let Some(diff) = &history.ready {
                    diff.show(
                        ui,
                        [tab.doc.rope(), target],
                        &self.settings,
                        &mut history.horizontal,
                        reset_scroll,
                    );
                } else {
                    ui.centered_and_justified(|ui| ui.spinner());
                }
            });
        if cancel {
            tab.views[self.focused_pane].focus = true;
        } else if copy {
            let mut doc = Document::from_rope(target.clone());
            doc.bom = tab.doc.bom;
            doc.line_ending = tab.doc.line_ending;
            doc.mark_unsaved();
            let language = tab.language;
            let name = format!("Copy of {}", tab.title);
            self.new_document();
            let copy = self.tabs.last_mut().unwrap();
            copy.doc = doc;
            copy.title = name;
            copy.language = language;
            copy.syntax = Service::new(language, ctx.clone());
        } else if restore && before == history.index {
            tab.doc.rewind(history.index);
            tab.views[self.focused_pane].focus = true;
            tab.views[self.focused_pane].reveal = true;
            self.log("Restored earlier version · Undo to go back");
        } else {
            self.rewind = Some(history);
            return;
        }
        ctx.request_repaint();
    }
}

fn timeline(ui: &mut Ui, index: &mut usize, last: usize, saved: Option<usize>, accent: Color32) {
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click_and_drag());
    let track = area.shrink2(vec2(8., 0.));
    let x = |n: usize| egui::lerp(track.x_range(), n as f32 / last.max(1) as f32);
    let y = area.top() + 12.;
    if (response.clicked() || response.dragged())
        && let Some(p) = response.interact_pointer_pos()
    {
        *index = (egui::remap_clamp(p.x, track.x_range(), 0.0..=last as f32)).round() as usize;
    }
    let painter = ui.painter();
    painter.line_segment(
        [pos2(x(0), y), pos2(track.right(), y)],
        Stroke::new(2., theme::BORDER),
    );
    painter.line_segment([pos2(x(0), y), pos2(x(*index), y)], Stroke::new(2., accent));
    for n in (0..=last).step_by((last * 6).div_ceil((track.width() as usize).max(1)).max(1)) {
        let color = if n <= *index { accent } else { theme::MUTED };
        painter.circle_filled(pos2(x(n), y), 2.5, color);
    }
    if let Some(n) = saved {
        painter.circle_stroke(pos2(x(n), y), 6., Stroke::new(1.5, GREEN));
    }
    painter.circle_filled(pos2(x(*index), y), 7., accent);
    painter.circle_filled(pos2(x(*index), y), 3., Color32::BLACK);
    painter.text(
        area.left_bottom(),
        Align2::LEFT_BOTTOM,
        "Oldest",
        FontId::proportional(12.),
        theme::MUTED,
    );
    painter.text(
        area.right_bottom(),
        Align2::RIGHT_BOTTOM,
        "Most recent",
        FontId::proportional(12.),
        theme::MUTED,
    );
}

impl Comparison {
    fn show(
        &self,
        ui: &mut Ui,
        texts: [&Rope; 2],
        settings: &Settings,
        scroll: &mut f32,
        reset_scroll: bool,
    ) {
        let palette = theme::palette(settings);
        let width = ui.available_width() / 2.;
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        for (side, label) in ["Current", "After restore"].into_iter().enumerate() {
            let start = header.left_center() + vec2(width * side as f32 + 22., 0.);
            let painter = ui.painter();
            painter.text(
                start,
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(15.),
                theme::TEXT,
            );
            let detail = if self.limited {
                format!("{} bytes", texts[side].len_bytes())
            } else {
                format!("{}{}", ["−", "+"][side], self.counts[side])
            };
            painter.text(
                start + vec2(width - 48., 0.),
                Align2::RIGHT_CENTER,
                detail,
                FontId::monospace(14.),
                [RED, GREEN][side],
            );
        }
        if self.limited {
            ui.centered_and_justified(|ui| {
                ui.label("Comparison unavailable. Use Open as copy to inspect the earlier text.")
            });
            return;
        }
        if self.counts == [0, 0] {
            ui.centered_and_justified(|ui| ui.label("Both versions have the same text."));
            return;
        }
        let font = FontId::monospace(12.);
        let h = settings.font_size * 1.75;
        let first = self.rows.iter().position(|row| row.changed).unwrap_or(0);
        let advance = ui.fonts_mut(|f| f.glyph_width(&editor::code_font(settings), 'M'));
        let max_scroll = (self.longest as f32 * advance + 86. - width).max(0.);
        *scroll = scroll.min(max_scroll);
        if max_scroll > 0. {
            ui.spacing_mut().slider_width = ui.available_width() - 12.;
            ui.add(egui::Slider::new(scroll, 0.0..=max_scroll).show_value(false));
        }
        let body = ui.available_rect_before_wrap();
        ui.painter().vline(
            body.center().x,
            body.y_range(),
            Stroke::new(1., theme::BORDER),
        );
        ui.spacing_mut().item_spacing.y = 0.;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("rewind-scroll")
            .auto_shrink([false, false]);
        if reset_scroll {
            area = area.vertical_scroll_offset(first.saturating_sub(5) as f32 * h);
        }
        area.show_rows(ui, h, self.rows.len(), |ui, visible| {
            let top = ui.cursor().top();
            for (offset, row) in self.rows[visible].iter().enumerate() {
                let y = top + offset as f32 * h;
                for side in 0..2 {
                    let x = body.left() + width * side as f32;
                    let rect = egui::Rect::from_min_size(pos2(x + 1., y), vec2(width - 2., h));
                    let painter = ui.painter_at(rect);
                    let Some(line) = row.lines[side] else {
                        painter.rect_filled(rect, 0., palette.surface);
                        continue;
                    };
                    let color = if row.changed {
                        [RED, GREEN][side]
                    } else {
                        theme::MUTED
                    };
                    if row.changed {
                        painter.rect_filled(rect, 0., color.gamma_multiply(0.115));
                        painter.rect_filled(
                            egui::Rect::from_min_size(rect.min, vec2(2., h)),
                            0.,
                            color,
                        );
                        painter.text(
                            pos2(x + 58., y + h / 2.),
                            Align2::CENTER_CENTER,
                            ["−", "+"][side],
                            font.clone(),
                            color,
                        );
                    }
                    painter.text(
                        pos2(x + 43., y + h / 2.),
                        Align2::RIGHT_CENTER,
                        line + 1,
                        font.clone(),
                        color,
                    );
                    let source = texts[side];
                    let raw = source.line(line);
                    let mut text = raw.slice(..raw.len_chars().min(2048)).to_string();
                    if raw.len_chars() > 2048 {
                        text.push('…');
                    }
                    let clean = text.trim_end_matches(['\n', '\r']);
                    let code = editor::preview_line(
                        ui,
                        clean,
                        source.line_to_byte(line),
                        &self.spans[side],
                        settings,
                    );
                    let pos = pos2(x + 73. - *scroll, y + (h - code.size().y) / 2.);
                    let mut clip = rect;
                    clip.min.x = x + 70.;
                    painter.with_clip_rect(clip).galley(pos, code, theme::TEXT);
                }
            }
        });
    }
}

/// A real, editable scratch buffer. No workspace, language server, or disk writes.
fn demo_document() -> Document {
    let mut doc = Document::new(
        r#"fn slug(title: &str) -> String {
    title.to_owned()
}

fn main() {
    let title = "  Moon   Landing  ";
    println!("{}", slug(title));
}

#[test]
fn collapses_spaces() {
    assert_eq!(slug("Moon   Landing"), "moon-landing");
}
"#,
    );
    // Six ordinary edits, including a refactor that breaks the example test.
    let start = doc.index(1, 4);
    let mut end = doc.index(1, usize::MAX);
    for body in [
        "title.trim().to_owned()",
        "title.trim().to_lowercase()",
        "title\n        .split_whitespace()\n        .collect::<Vec<_>>()\n        .join(\"-\")\n        .to_lowercase()",
        "title.trim().to_lowercase().replace(' ', \"-\")",
        "let words = title.trim().to_lowercase();\n    words.replace(' ', \"-\")",
        "let words = title.trim().to_lowercase();\n    let parts = words.split(' ');\n    parts.collect::<Vec<_>>().join(\"-\")",
    ] {
        doc.replace(start..end, body);
        end = doc.selection.head;
    }
    doc.mark_unsaved();
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligns_changes_in_restore_direction() {
        let diff = Comparison::build(
            [
                Rope::from_str("same\r\né\r\nlost\r\nend"),
                Rope::from_str("same\r\n🍎\r\nend"),
            ],
            Language::PlainText,
            4,
        );
        assert_eq!(diff.counts, [2, 1]);
        assert_eq!(diff.rows[2].lines, [Some(2), None]);
        assert_eq!(diff.rows[3].lines, [Some(3), Some(2)]);
        assert!(!diff.rows[3].changed);
        let diff = Comparison::build(
            [Rope::new(), Rope::from_str("🦀\n")],
            Language::PlainText,
            4,
        );
        assert_eq!(diff.counts, [0, 1]);
        assert_eq!(diff.rows[0].lines, [None, Some(0)]);
    }
    #[test]
    fn demo_supports_restore_then_undo() {
        let mut doc = demo_document();
        assert_eq!(doc.history_len(), 6);
        let latest = doc.rope().clone();
        assert!(latest.to_string().contains("words.split(' ')"));
        assert!(
            doc.history_text(3)
                .unwrap()
                .to_string()
                .contains(".split_whitespace()")
        );
        assert!(doc.rewind(1));
        assert!(doc.rope().to_string().contains("trim().to_owned()"));
        doc.undo();
        assert_eq!(doc.rope(), &latest);
        assert!(doc.is_dirty());
    }
    #[test]
    fn limits_expensive_previews() {
        assert!(
            Comparison::build(
                [Rope::from_str(&"\n".repeat(50_000)), Rope::new()],
                Language::Rust,
                4
            )
            .limited
        );
    }
}
