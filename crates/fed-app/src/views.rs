use super::*;

impl Fed {
    pub(super) fn header(&mut self, ui: &mut Ui) {
        let mut action = None;
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new("FED").size(18.0).strong().color(theme::TEXT));
            ui.add_space(12.0);
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    for (label, act) in [
                        ("New file                       Ctrl / Cmd N", Action::New),
                        ("Open file…                     Ctrl / Cmd O", Action::Open),
                        (
                            "Open folder…                   Ctrl / Cmd Shift O",
                            Action::Folder,
                        ),
                        ("Save                           Ctrl / Cmd S", Action::Save),
                        (
                            "Save As…                       Ctrl / Cmd Shift S",
                            Action::SaveAs,
                        ),
                        ("Close tab                      Ctrl / Cmd W", Action::Close),
                    ] {
                        if ui.button(label).clicked() {
                            action = Some(act);
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if let Some(index) = self.active_index() {
                        let doc = &mut self.tabs[index].doc;
                        if ui.button("Undo").clicked() {
                            doc.undo();
                            ui.close();
                        }
                        if ui.button("Redo").clicked() {
                            doc.redo();
                            ui.close();
                        }
                        if ui.button("Rewind edits…").clicked() {
                            action = Some(Action::Rewind);
                            ui.close();
                        }
                        if ui.button("Duplicate lines").clicked() {
                            doc.duplicate_lines();
                            ui.close();
                        }
                    }
                    if ui.button("Find and replace…").clicked() {
                        action = Some(Action::Find);
                        ui.close();
                    }
                    if ui.button("Go to line…").clicked() {
                        action = Some(Action::Goto);
                        ui.close();
                    }
                });
                ui.menu_button("View", |ui| {
                    for (label, act) in [
                        ("Toggle sidebar", Action::Sidebar),
                        ("Toggle terminal", Action::Terminal),
                        ("Split editor", Action::Split),
                        ("Settings…", Action::Settings),
                        ("Command palette…", Action::Palette),
                    ] {
                        if ui.button(label).clicked() {
                            action = Some(act);
                            ui.close();
                        }
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(crate::RELEASE_LABEL)
                        .size(10.0)
                        .color(theme::MUTED),
                );
                let title = self
                    .workspace
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Commands".into());
                let modifier = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl"
                };
                if ui
                    .add_sized(
                        [240.0, 28.0],
                        egui::Button::new(
                            RichText::new(format!("{title}        {modifier}+Shift+P"))
                                .size(12.0)
                                .color(theme::MUTED),
                        ),
                    )
                    .clicked()
                {
                    action = Some(Action::Palette);
                }
            });
        });
        if let Some(action) = action {
            self.action(action);
        }
    }
    pub(super) fn activity_bar(&mut self, ui: &mut Ui) {
        ui.add_space(7.0);
        for (activity, label, icon) in [
            (Activity::Explorer, "Explorer", 0),
            (Activity::Search, "Search", 1),
            (Activity::Git, "Source control", 2),
            (Activity::Extensions, "Extensions foundation", 3),
        ] {
            if activity_button(
                ui,
                icon,
                self.activity == activity && self.settings.sidebar_visible,
                &self.settings.accent,
            )
            .on_hover_text(label)
            .clicked()
            {
                if self.activity == activity {
                    self.settings.sidebar_visible = !self.settings.sidebar_visible;
                } else {
                    self.activity = activity;
                    self.settings.sidebar_visible = true;
                }
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if activity_button(ui, 4, self.settings_open, &self.settings.accent)
                .on_hover_text("Settings")
                .clicked()
            {
                self.settings_open = !self.settings_open;
            }
        });
    }
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(match self.activity {
                    Activity::Explorer => "EXPLORER",
                    Activity::Search => "SEARCH",
                    Activity::Git => "SOURCE CONTROL",
                    Activity::Extensions => "EXTENSIONS",
                })
                .size(11.0)
                .strong()
                .color(theme::MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("↻")
                    .on_hover_text("Refresh workspace")
                    .clicked()
                {
                    self.refresh();
                }
                if self.activity == Activity::Explorer
                    && let Some(root) = &self.workspace
                    && ui
                        .small_button("+")
                        .on_hover_text("New file in workspace")
                        .clicked()
                {
                    self.name_input.clear();
                    self.confirm = Some(Confirm::Create(root.clone(), false));
                }
            });
        });
        ui.add_space(8.0);
        match self.activity {
            Activity::Explorer => {
                if let Some(root) = self.workspace.clone() {
                    ui.label(
                        RichText::new(
                            root.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_uppercase(),
                        )
                        .strong()
                        .size(12.0),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("explorer-scroll")
                        .show(ui, |ui| self.directory(ui, &root, 0));
                } else {
                    ui.add_space(14.0);
                    if ui.button("Open folder…").clicked() {
                        self.action(Action::Folder);
                    }
                }
            }
            Activity::Search => {
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.workspace_query)
                        .hint_text("Search workspace…")
                        .desired_width(f32::INFINITY),
                );
                let search = ui.button("Search files").clicked()
                    || input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if search {
                    if let Some(root) = &self.workspace {
                        self.search_generation += 1;
                        self.jobs.search(
                            root.clone(),
                            self.workspace_query.clone(),
                            self.search_generation,
                        );
                        self.status = "Searching workspace…".into();
                    } else {
                        self.log("Open a folder to search its files.");
                    }
                }
                ui.label(RichText::new("Literal, case-sensitive · respects .gitignore\nUTF-8 files ≤ 2 MiB · up to 1000 results").size(10.0).color(theme::MUTED));
                self.search_list(ui);
            }
            Activity::Git => {
                ui.label(
                    RichText::new(if self.branch.is_empty() {
                        "No branch"
                    } else {
                        &self.branch
                    })
                    .strong(),
                );
                ui.label(RichText::new("Read-only working tree status").color(theme::MUTED));
                if ui.button("Refresh status").clicked() {
                    self.refresh();
                }
                egui::ScrollArea::both().show(ui, |ui| {
                    if self.git_status.is_empty() {
                        ui.label("Working tree clean");
                    } else {
                        ui.label(RichText::new(&self.git_status).monospace().size(11.0));
                    }
                });
            }
            Activity::Extensions => {
                ui.add_space(18.0);
                ui.label(RichText::new("Room to grow.").strong().size(20.0));
                ui.add_space(12.0);
                ui.label("FED's language, terminal, configuration, and editor modules are separate Rust crates.");
                ui.add_space(12.0);
                ui.label(RichText::new("An extension host and marketplace are planned. No extensions are loaded or executed in this version.").color(theme::MUTED));
            }
        }
    }
    pub(super) fn directory(&mut self, ui: &mut Ui, path: &Path, depth: usize) {
        if depth > 32 {
            ui.label("Directory depth limit reached");
            return;
        }
        let Some(entries) = self.directories.get(path).cloned().flatten() else {
            ui.spinner();
            return;
        };
        for entry in entries {
            let name = entry
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let open = self.expanded.contains(&entry.path);
            let selected = self
                .tabs
                .iter()
                .any(|t| t.id == self.active && t.path.as_ref() == Some(&entry.path));
            let response = ui
                .horizontal(|ui| {
                    ui.add_space(depth as f32 * 13.0);
                    ui.label(
                        RichText::new(if entry.directory {
                            if open { "⌄" } else { "›" }
                        } else {
                            file_badge(&entry.path)
                        })
                        .color(theme::MUTED)
                        .monospace()
                        .size(11.0),
                    );
                    ui.add(
                        egui::Button::selectable(selected, RichText::new(&name).size(12.0))
                            .frame(false),
                    )
                })
                .inner;
            if response.clicked() {
                if entry.directory {
                    if open {
                        self.expanded.remove(&entry.path);
                    } else {
                        self.expanded.insert(entry.path.clone());
                        if !self.directories.contains_key(&entry.path) {
                            self.list(entry.path.clone());
                        }
                    }
                } else {
                    self.open_file(entry.path.clone());
                }
            }
            response.context_menu(|ui| {
                if entry.directory {
                    if ui.button("New file…").clicked() {
                        self.name_input.clear();
                        self.confirm = Some(Confirm::Create(entry.path.clone(), false));
                        ui.close();
                    }
                    if ui.button("New folder…").clicked() {
                        self.name_input.clear();
                        self.confirm = Some(Confirm::Create(entry.path.clone(), true));
                        ui.close();
                    }
                }
                if ui.button("Rename…").clicked() {
                    self.name_input = name.clone();
                    self.confirm = Some(Confirm::Rename(entry.path.clone()));
                    ui.close();
                }
                if ui.button("Move to trash…").clicked() {
                    self.confirm = Some(Confirm::Delete(entry.path.clone()));
                    ui.close();
                }
                if ui.button("Copy path").clicked() {
                    ui.ctx().copy_text(entry.path.display().to_string());
                    ui.close();
                }
            });
            if entry.directory && open {
                self.directory(ui, &entry.path, depth + 1);
            }
        }
    }
    pub(super) fn tab_strip(&mut self, ui: &mut Ui) {
        let palette = theme::palette(&self.settings);
        let mut close = None;
        egui::ScrollArea::horizontal()
            .id_salt("tab-strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for tab in &mut self.tabs {
                        let active = tab.id == self.active;
                        let frame = egui::Frame::new()
                            .fill(if active {
                                palette.background
                            } else {
                                palette.surface
                            })
                            .inner_margin(egui::Margin::symmetric(12, 5));
                        let response = frame
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(
                                            tab.path.as_ref().map_or("TXT", |p| file_badge(p)),
                                        )
                                        .size(10.0)
                                        .monospace()
                                        .color(theme::MUTED),
                                    );
                                    if ui.selectable_label(active, &tab.title).clicked() {
                                        self.active = tab.id;
                                        self.focused_document = tab.id;
                                        self.focused_pane = 0;
                                        tab.views[0].focus = true;
                                    }
                                    let marker = if tab.doc.is_dirty() { "●" } else { "×" };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(marker)
                                                    .size(13.0)
                                                    .color(theme::MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Close tab")
                                        .clicked()
                                    {
                                        close = Some(tab.id);
                                    }
                                });
                            })
                            .response;
                        if active {
                            ui.painter().line_segment(
                                [response.rect.left_bottom(), response.rect.right_bottom()],
                                egui::Stroke::new(
                                    2.0,
                                    Color32::from_rgb(
                                        self.settings.accent[0],
                                        self.settings.accent[1],
                                        self.settings.accent[2],
                                    ),
                                ),
                            );
                        }
                        if let Some(path) = &tab.path {
                            response.on_hover_text(path.display().to_string());
                        }
                    }
                    if ui
                        .add_sized([32.0, 28.0], egui::Button::new("+").frame(false))
                        .on_hover_text("New file")
                        .clicked()
                    {
                        self.new_document();
                    }
                });
            });
        if let Some(id) = close {
            self.close_tab(id);
        }
    }
    pub(super) fn find_bar(&mut self, ui: &mut Ui) {
        let mut next = false;
        let mut replace = false;
        let mut all = false;
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.find)
                    .hint_text("Find in document")
                    .desired_width(190.0),
            );
            if self.find_focus {
                response.request_focus();
                self.find_focus = false;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                next = true;
            }
            ui.checkbox(&mut self.match_case, "Aa");
            if ui.button("Next").clicked() {
                next = true;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.replacement)
                    .hint_text("Replace")
                    .desired_width(150.0),
            );
            if ui.button("Replace").clicked() {
                replace = true;
            }
            if ui.button("All").clicked() {
                all = true;
            }
            if ui.small_button("×").clicked() {
                self.find_open = false;
            }
        });
        if let Some(index) = self.active_index() {
            let tab = &mut self.tabs[index];
            if all {
                let count = tab
                    .doc
                    .replace_all(&self.find, &self.replacement, self.match_case);
                self.status = format!("Replaced {count} matches");
            }
            if replace && !tab.doc.selection.is_empty() {
                let selected = tab.doc.selected_text();
                if selected == self.find
                    || !self.match_case && selected.to_lowercase() == self.find.to_lowercase()
                {
                    tab.doc.insert(&self.replacement);
                    next = true;
                }
            }
            if next || replace {
                if let Some(range) =
                    tab.doc
                        .find_next(&self.find, tab.doc.selection.range().end, self.match_case)
                {
                    tab.doc.selection = Selection {
                        anchor: range.start,
                        head: range.end,
                    };
                    tab.views[self.focused_pane].reveal = true;
                } else {
                    self.status = "No matches".into();
                }
            }
        }
    }
    pub(super) fn editor(&mut self, ui: &mut Ui, id: u64, pane: usize) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        ui.horizontal(|ui| {
            let tab = &self.tabs[index];
            ui.label(
                RichText::new(
                    tab.path
                        .as_ref()
                        .map(|p| {
                            self.workspace
                                .as_ref()
                                .and_then(|root| p.strip_prefix(root).ok())
                                .unwrap_or(p)
                                .display()
                                .to_string()
                        })
                        .unwrap_or_else(|| tab.title.clone()),
                )
                .size(11.0)
                .color(theme::MUTED),
            );
            if pane == 1 && ui.small_button("×").on_hover_text("Close split").clicked() {
                self.secondary = None;
            }
        });
        let tab = &mut self.tabs[index];
        editor::show(
            ui,
            Id::new(("document", tab.id, pane)),
            &mut tab.doc,
            &mut tab.views[pane],
            &self.settings,
            tab.language,
            &tab.spans,
        );
        if ui.memory(|m| m.focused()) == Some(Id::new(("document", tab.id, pane))) {
            self.focused_document = id;
            self.focused_pane = pane;
        }
    }
    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let available = ui.available_rect_before_wrap();
        let width = available.width().min(320.0);
        let rect = egui::Rect::from_center_size(available.center(), egui::vec2(width, 230.0));
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        content.label(RichText::new("FED").size(36.0).strong().color(theme::TEXT));
        content.label(
            RichText::new("Fast Editor :D")
                .size(15.0)
                .color(theme::MUTED),
        );
        content.add_space(22.0);
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        let key = |name: &str, fallback| {
            self.settings
                .shortcuts
                .get(name)
                .map_or(fallback, String::as_str)
        };
        for (label, shortcut, action) in [
            (
                "Open folder…",
                format!("{modifier}+Shift+O"),
                Action::Folder,
            ),
            (
                "Open file…",
                format!("{modifier}+{}", key("open", "O")),
                Action::Open,
            ),
            (
                "New file",
                format!("{modifier}+{}", key("new", "N")),
                Action::New,
            ),
        ] {
            content.horizontal(|ui| {
                if ui
                    .add_sized([152.0, 32.0], egui::Button::new(label).frame(false))
                    .clicked()
                {
                    self.action(action);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(shortcut)
                            .monospace()
                            .size(11.0)
                            .color(theme::MUTED),
                    );
                });
            });
        }
    }
    pub(super) fn search_list(&mut self, ui: &mut Ui) {
        let mut jump = None;
        egui::ScrollArea::vertical()
            .id_salt("search-results")
            .show(ui, |ui| {
                for result in &self.search_results {
                    let path = self
                        .workspace
                        .as_ref()
                        .and_then(|root| result.path.strip_prefix(root).ok())
                        .unwrap_or(&result.path);
                    if ui
                        .button(
                            RichText::new(format!(
                                "{}:{}\n{}",
                                path.display(),
                                result.line + 1,
                                result.preview
                            ))
                            .size(11.0),
                        )
                        .clicked()
                    {
                        jump = Some(result.clone());
                    }
                }
            });
        if let Some(result) = jump {
            self.jump(result.path, result.line, 0, false);
        }
    }
    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        let mut start = false;
        let mut close = false;
        ui.horizontal(|ui| {
            for (panel, label) in [
                (Bottom::Terminal, "TERMINAL"),
                (Bottom::Problems, "PROBLEMS"),
                (Bottom::Output, "OUTPUT"),
                (Bottom::Search, "SEARCH RESULTS"),
            ] {
                if ui
                    .selectable_label(self.bottom == panel, RichText::new(label).size(10.0))
                    .clicked()
                {
                    self.bottom = panel;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").clicked() {
                    self.panel_open = false;
                }
                if self.bottom == Bottom::Terminal {
                    if ui.small_button("+").on_hover_text("New terminal").clicked() {
                        start = true;
                    }
                    if ui.small_button("Close session").clicked() {
                        close = true;
                    }
                    egui::ComboBox::from_id_salt("terminal-session")
                        .selected_text(format!("Shell {}", self.terminal_index + 1))
                        .show_ui(ui, |ui| {
                            for i in 0..self.terminals.len() {
                                ui.selectable_value(
                                    &mut self.terminal_index,
                                    i,
                                    format!("Shell {}", i + 1),
                                );
                            }
                        });
                }
            });
        });
        ui.separator();
        if close && self.terminal_index < self.terminals.len() {
            self.terminals.remove(self.terminal_index);
            self.terminal_index = self
                .terminal_index
                .min(self.terminals.len().saturating_sub(1));
        }
        if start {
            self.start_terminal();
        }
        match self.bottom {
            Bottom::Terminal => {
                if let Some(terminal) = self.terminals.get_mut(self.terminal_index) {
                    fed_ui::terminal::show(
                        ui,
                        Id::new(("terminal", self.terminal_index)),
                        terminal,
                        self.settings.font_size - 1.0,
                        self.terminal_focus,
                    );
                    self.terminal_focus = false;
                } else if self.terminal_starting {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Starting shell…");
                    });
                } else if ui.button("Start a terminal").clicked() {
                    self.start_terminal();
                }
            }
            Bottom::Output => {
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for message in &self.output {
                            ui.label(RichText::new(message).monospace().size(11.0));
                        }
                    });
            }
            Bottom::Search => self.search_list(ui),
            Bottom::Problems => {
                let mut jump = None;
                egui::ScrollArea::vertical().show(ui,|ui|{
                    if self.lsp.is_none() {ui.label("Start Rust language services from the command palette to receive diagnostics.");}
                    for (uri,diagnostics) in &self.diagnostics {
                        for diagnostic in diagnostics {
                            let line=diagnostic["range"]["start"]["line"].as_u64().unwrap_or(0) as usize;
                            let col=diagnostic["range"]["start"]["character"].as_u64().unwrap_or(0) as usize;
                            let message=diagnostic["message"].as_str().unwrap_or("");
                            if ui.button(RichText::new(format!("{}:{}  {message}",uri.rsplit('/').next().unwrap_or(uri),line+1)).color(if diagnostic["severity"]==1 {Color32::from_rgb(236,148,151)} else {Color32::from_rgb(226,202,152)})).clicked()&& let Ok(path)=lsp::uri_path(uri) {jump=Some((path,line,col));}
                        }
                    }
                });
                if let Some((path, line, col)) = jump {
                    self.jump(path, line, col, true);
                }
            }
        }
    }
    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        let mut language_change = None;
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            if !self.branch.is_empty() {
                ui.label(RichText::new(format!("⑂ {}", self.branch)).size(11.0));
                ui.separator();
            }
            let count: usize = self.diagnostics.values().map(Vec::len).sum();
            if ui.small_button(format!("{count} problems")).clicked() {
                self.panel_open = true;
                self.bottom = Bottom::Problems;
            }
            if self.busy > 0 {
                ui.spinner();
            }
            ui.label(
                RichText::new(self.status.chars().take(70).collect::<String>())
                    .size(10.0)
                    .color(theme::MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(index) = self.active_index() {
                    let tab = &self.tabs[index];
                    let (line, col) = tab.doc.position(tab.doc.selection.head);
                    egui::ComboBox::from_id_salt("language")
                        .width(85.0)
                        .selected_text(RichText::new(tab.language.name()).size(11.0))
                        .show_ui(ui, |ui| {
                            for language in Language::ALL {
                                if ui
                                    .selectable_label(tab.language == language, language.name())
                                    .clicked()
                                {
                                    language_change = Some(language);
                                }
                            }
                        });
                    ui.label(RichText::new(tab.doc.line_ending.label()).size(11.0));
                    ui.label(
                        RichText::new(if tab.doc.bom { "UTF-8 BOM" } else { "UTF-8" }).size(11.0),
                    );
                    if ui
                        .small_button(format!(
                            "{}: {}",
                            if self.settings.insert_spaces {
                                "Spaces"
                            } else {
                                "Tabs"
                            },
                            self.settings.tab_width
                        ))
                        .clicked()
                    {
                        self.settings_open = true;
                    }
                    ui.label(RichText::new(format!("Ln {}, Col {}", line + 1, col + 1)).size(11.0));
                    if tab.doc.history_len() > 0
                        && ui
                            .small_button("Rewind")
                            .on_hover_text("Preview edit history")
                            .clicked()
                    {
                        self.action(Action::Rewind);
                    }
                }
            });
        });
        if let (Some(language), Some(index)) = (language_change, self.active_index()) {
            let tab = &mut self.tabs[index];
            tab.language = language;
            tab.syntax = Service::new(language, self.jobs.ctx.clone());
            tab.highlight_requested = None;
            tab.spans.clear();
        }
    }
}

fn file_badge(path: &Path) -> &'static str {
    match Language::detect(path) {
        Language::Rust => "RS",
        Language::Python => "PY",
        Language::JavaScript => "JS",
        Language::TypeScript | Language::Tsx => "TS",
        Language::Json => "{}",
        Language::Toml => "≡",
        Language::Html => "<>",
        Language::Css => "#",
        Language::Markdown => "M↓",
        Language::C | Language::Cpp => "C",
        _ => "·",
    }
}

fn activity_button(ui: &mut Ui, icon: usize, active: bool, accent: &[u8; 3]) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(43.0, 44.0), egui::Sense::click());
    let painter = ui.painter();
    if active || response.hovered() {
        painter.rect_filled(
            rect.shrink(4.0),
            5.0,
            ui.visuals().widgets.hovered.weak_bg_fill,
        );
    }
    let color = if active {
        Color32::from_rgb(accent[0], accent[1], accent[2])
    } else {
        theme::MUTED
    };
    let stroke = egui::Stroke::new(1.5, color);
    let c = rect.center();
    if active {
        painter.line_segment(
            [
                rect.left_top() + egui::vec2(0.0, 10.0),
                rect.left_bottom() - egui::vec2(0.0, 10.0),
            ],
            egui::Stroke::new(2.0, color),
        );
    }
    let line = |a: egui::Vec2, b: egui::Vec2| {
        painter.line_segment([c + a, c + b], stroke);
    };
    match icon {
        0 => {
            painter.rect_stroke(
                egui::Rect::from_min_size(c - egui::vec2(6.0, 8.0), egui::vec2(13.0, 16.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            line(egui::vec2(-9.0, -4.0), egui::vec2(-9.0, 10.0));
            line(egui::vec2(-9.0, 10.0), egui::vec2(3.0, 10.0));
        }
        1 => {
            painter.circle_stroke(c - egui::vec2(2.0, 2.0), 6.5, stroke);
            line(egui::vec2(3.0, 3.0), egui::vec2(9.0, 9.0));
        }
        2 => {
            for offset in [
                egui::vec2(-5.0, -7.0),
                egui::vec2(6.0, -5.0),
                egui::vec2(-5.0, 8.0),
            ] {
                painter.circle_stroke(c + offset, 2.3, stroke);
            }
            line(egui::vec2(-5.0, -4.0), egui::vec2(-5.0, 5.0));
            line(egui::vec2(-5.0, 2.0), egui::vec2(6.0, -2.0));
        }
        3 => {
            for offset in [
                egui::vec2(-8.0, -8.0),
                egui::vec2(2.0, -8.0),
                egui::vec2(-8.0, 2.0),
                egui::vec2(2.0, 2.0),
            ] {
                painter.rect_stroke(
                    egui::Rect::from_min_size(c + offset, egui::vec2(6.0, 6.0)),
                    1.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        _ => {
            painter.circle_stroke(c, 7.0, stroke);
            painter.circle_stroke(c, 2.5, stroke);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let v = egui::vec2(angle.cos(), angle.sin());
                line(v * 7.0, v * 10.0);
            }
        }
    }
    response
}

impl Fed {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.settings_open {
            self.settings_dialog(ctx);
        }
        if self.goto_open {
            let mut open = true;
            let mut jump = false;
            egui::Window::new("Go to line")
                .id(Id::new("goto"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Line number, or line:column");
                    let response = ui.text_edit_singleline(&mut self.goto);
                    if !response.has_focus() {
                        response.request_focus();
                    }
                    if ui.button("Go").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        jump = true;
                    }
                });
            if jump {
                let mut parts = self.goto.split(':');
                if let Some(line) = parts.next().and_then(|s| s.parse::<usize>().ok()) {
                    let column = parts
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1);
                    if let Some(index) = self.active_index() {
                        let tab = &mut self.tabs[index];
                        tab.doc.set_cursor(
                            tab.doc
                                .index(line.saturating_sub(1), column.saturating_sub(1)),
                            false,
                        );
                        tab.views[self.focused_pane].reveal = true;
                        tab.views[self.focused_pane].focus = true;
                    }
                    open = false;
                }
            }
            self.goto_open = open;
        }
        if self.palette_open {
            let mut open = true;
            let mut action = None;
            egui::Window::new("Command palette")
                .id(Id::new("commands"))
                .default_width(480.0)
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.palette_query)
                            .hint_text("Type a command…")
                            .desired_width(f32::INFINITY),
                    );
                    if self.palette_focus {
                        response.request_focus();
                        self.palette_focus = false;
                    }
                    let query = self.palette_query.to_lowercase();
                    let commands = [
                        ("Editor: Rewind edits", Action::Rewind),
                        ("Try Rewind in a scratch tab", Action::Demo),
                        ("File: New file", Action::New),
                        ("File: Open file…", Action::Open),
                        ("File: Open folder…", Action::Folder),
                        ("File: Save", Action::Save),
                        ("File: Save As…", Action::SaveAs),
                        ("Editor: Find and replace", Action::Find),
                        ("Editor: Go to line", Action::Goto),
                        ("View: Toggle sidebar", Action::Sidebar),
                        ("View: Toggle terminal", Action::Terminal),
                        ("View: Toggle split editor", Action::Split),
                        ("Preferences: Settings", Action::Settings),
                        (
                            "Rust: Start / restart rust-analyzer",
                            Action::LanguageServices,
                        ),
                    ];
                    for (label, act) in commands {
                        if label.to_lowercase().contains(&query)
                            && ui
                                .add_sized([460.0, 29.0], egui::Button::new(label).frame(false))
                                .clicked()
                        {
                            action = Some(act);
                        }
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(&self.lsp_status)
                            .size(11.0)
                            .color(theme::MUTED),
                    );
                });
            self.palette_open = open;
            if let Some(action) = action {
                self.palette_open = false;
                self.action(action);
            }
        }
        if let Some(confirm) = self.confirm.clone() {
            self.confirm_dialog(ctx, confirm);
        }
        if self.language_result.is_some() {
            self.language_dialog(ctx);
        }
    }
    pub(super) fn settings_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut save = false;
        let mut choose_font = false;
        let mut reset_font = false;
        egui::Window::new("Preferences")
            .id(Id::new("settings"))
            .default_width(540.0)
            .open(&mut open)
            .show(ctx, |ui| {
                egui::Grid::new("settings-grid")
                    .num_columns(2)
                    .spacing([24.0, 14.0])
                    .show(ui, |ui| {
                        ui.label("Theme");
                        egui::ComboBox::from_id_salt("theme-setting")
                            .selected_text(&self.settings.theme)
                            .show_ui(ui, |ui| {
                                for name in ["Graphite", "Midnight"] {
                                    self.settings_dirty |= ui
                                        .selectable_value(
                                            &mut self.settings.theme,
                                            name.into(),
                                            name,
                                        )
                                        .changed();
                                }
                            });
                        ui.end_row();
                        ui.label("Accent color");
                        self.settings_dirty |= ui
                            .color_edit_button_srgb(&mut self.settings.accent)
                            .changed();
                        ui.end_row();
                        ui.label("Font size");
                        self.settings_dirty |= ui
                            .add(
                                egui::Slider::new(&mut self.settings.font_size, 10.0..=32.0)
                                    .suffix(" pt"),
                            )
                            .changed();
                        ui.end_row();
                        ui.label("Editor font");
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(if self.settings.font_family == "Bundled Mono" {
                                    "Bundled Mono"
                                } else {
                                    Path::new(&self.settings.font_family)
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("Custom font")
                                })
                                .size(11.0),
                            );
                            ui.horizontal(|ui| {
                                choose_font = ui.button("Load TTF / OTF…").clicked();
                                reset_font = ui.button("Reset").clicked();
                            });
                        });
                        ui.end_row();
                        ui.label("Tab width");
                        self.settings_dirty |= ui
                            .add(egui::Slider::new(&mut self.settings.tab_width, 1..=16))
                            .changed();
                        ui.end_row();
                        ui.label("Indentation");
                        self.settings_dirty |= ui
                            .checkbox(&mut self.settings.insert_spaces, "Insert spaces")
                            .changed();
                        ui.end_row();
                        ui.label("Line numbers");
                        self.settings_dirty |= ui
                            .checkbox(&mut self.settings.line_numbers, "Show gutter")
                            .changed();
                        ui.end_row();
                        ui.label("Autosave");
                        self.settings_dirty |= ui
                            .checkbox(
                                &mut self.settings.autosave,
                                "After 2 seconds idle (named files)",
                            )
                            .changed();
                        ui.end_row();
                        ui.label("Sidebar");
                        self.settings_dirty |= ui
                            .checkbox(&mut self.settings.sidebar_visible, "Visible")
                            .changed();
                        ui.end_row();
                    });
                ui.add_space(14.0);
                ui.collapsing("Keyboard shortcuts", |ui| {
                    ui.label(
                        RichText::new(
                            "Use a unique key name, e.g. N or F2. Ctrl (Cmd on macOS) is added.",
                        )
                        .size(11.0)
                        .color(theme::MUTED),
                    );
                    egui::Grid::new("keybindings")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (action, key) in &mut self.settings.shortcuts {
                                ui.label(action);
                                self.settings_dirty |= ui
                                    .add(egui::TextEdit::singleline(key).desired_width(100.0))
                                    .changed();
                                ui.end_row();
                            }
                        });
                });
                ui.separator();
                ui.label(
                    RichText::new(self.settings_path.display().to_string())
                        .monospace()
                        .size(10.0)
                        .color(theme::MUTED),
                );
                if !self.config_writable {
                    ui.colored_label(
                        Color32::from_rgb(236, 148, 151),
                        "Your settings file is invalid. It is preserved; repair it before saving.",
                    );
                }
                save = ui
                    .add_enabled(self.config_writable, egui::Button::new("Save preferences"))
                    .clicked();
            });
        if self.settings_dirty {
            theme::apply(ctx, &self.settings);
        }
        if save {
            let mut used = HashSet::new();
            if self
                .settings
                .shortcuts
                .values()
                .any(|value| Key::from_name(value).is_none() || !used.insert(value.to_uppercase()))
            {
                self.log("Each shortcut must use a valid, unique egui key name.");
            } else {
                self.settings_dirty = false;
                self.persist_settings();
                self.status = "Preferences saved".into();
            }
        }
        if choose_font {
            self.jobs.spawn("font-dialog", || {
                let result = (|| {
                    let path = rfd::FileDialog::new()
                        .add_filter("Fonts", &["ttf", "otf"])
                        .pick_file()
                        .ok_or_else(|| anyhow::anyhow!("Font selection cancelled"))?;
                    let bytes = std::fs::read(&path)?;
                    ttf_parser::Face::parse(&bytes, 0)
                        .map_err(|_| anyhow::anyhow!("Invalid font file"))?;
                    Ok((path.display().to_string(), bytes))
                })()
                .map_err(|e: anyhow::Error| e.to_string());
                Message::Font(result)
            });
        }
        if reset_font {
            ctx.set_fonts(egui::FontDefinitions::default());
            self.settings.font_family = "Bundled Mono".into();
            self.persist_settings();
        }
        self.settings_open = open;
    }
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context, confirm: Confirm) {
        let mut dismiss = false;
        let mut save = None;
        let mut remove = None;
        let mut operation = None;
        egui::Modal::new(Id::new("confirmation")).show(ctx, |ui| {
            ui.set_min_width(420.0);
            match &confirm {
                Confirm::Close(id) => {
                    ui.heading("Save your changes?");
                    ui.label(
                        self.tabs
                            .iter()
                            .find(|t| t.id == *id)
                            .map(|t| format!("{} has unsaved changes.", t.title))
                            .unwrap_or_default(),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            save = Some(*id);
                            self.close_after_save = Some(*id);
                            dismiss = true;
                        }
                        if ui.button("Discard changes").clicked() {
                            remove = Some(*id);
                            dismiss = true;
                        }
                        if ui.button("Cancel").clicked() {
                            dismiss = true;
                        }
                    });
                }
                Confirm::Quit => {
                    ui.heading("Unsaved work");
                    ui.label("Save each changed document before closing, or discard all changes.");
                    let dirty: Vec<_> = self
                        .tabs
                        .iter()
                        .filter(|t| t.doc.is_dirty())
                        .map(|t| (t.id, t.title.clone(), t.saving))
                        .collect();
                    for (id, title, saving) in &dirty {
                        ui.horizontal(|ui| {
                            ui.label(title);
                            if ui.add_enabled(!saving, egui::Button::new("Save")).clicked() {
                                save = Some(*id);
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        if dirty.is_empty()
                            && !self.tabs.iter().any(|t| t.saving)
                            && ui.button("Close FED").clicked()
                        {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            dismiss = true;
                        }
                        if !dirty.is_empty() && ui.button("Discard all and close").clicked() {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            dismiss = true;
                        }
                        if ui.button("Keep editing").clicked() {
                            dismiss = true;
                        }
                    });
                }
                Confirm::Delete(path) => {
                    ui.heading("Move to trash?");
                    ui.label(path.display().to_string());
                    ui.label(
                        "Open documents become unsaved buffers so their content is preserved.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Move to trash").clicked() {
                            operation = Some((path.clone(), None, false, false));
                            dismiss = true;
                        }
                        if ui.button("Cancel").clicked() {
                            dismiss = true;
                        }
                    });
                }
                Confirm::Create(path, directory) => {
                    ui.heading(if *directory { "New folder" } else { "New file" });
                    ui.label(path.display().to_string());
                    ui.text_edit_singleline(&mut self.name_input);
                    ui.horizontal(|ui| {
                        if ui.button("Create").clicked() {
                            operation = Some((
                                path.clone(),
                                Some(self.name_input.clone()),
                                true,
                                *directory,
                            ));
                            dismiss = true;
                        }
                        if ui.button("Cancel").clicked() {
                            dismiss = true;
                        }
                    });
                }
                Confirm::Rename(path) => {
                    ui.heading("Rename");
                    ui.label(path.display().to_string());
                    ui.text_edit_singleline(&mut self.name_input);
                    ui.horizontal(|ui| {
                        if ui.button("Rename").clicked() {
                            operation =
                                Some((path.clone(), Some(self.name_input.clone()), false, false));
                            dismiss = true;
                        }
                        if ui.button("Cancel").clicked() {
                            dismiss = true;
                        }
                    });
                }
            }
        });
        if dismiss {
            self.confirm = None;
        }
        if let Some(id) = save {
            self.save(id, false);
        }
        if let Some(id) = remove {
            self.remove_tab(id);
        }
        if let Some((path, name, create, directory)) = operation {
            if !create
                && self.tabs.iter().any(|t| {
                    t.path.as_ref().is_some_and(|p| p.starts_with(&path))
                        && (t.doc.is_dirty() || t.saving)
                })
            {
                self.log("Save or close changed documents in this path before renaming or moving it to trash.");
                return;
            }
            self.jobs.spawn("file-operation", move || {
                Message::FileOperation(
                    (|| {
                        if create {
                            let destination =
                                files::child_path(&path, name.as_deref().unwrap_or(""))?;
                            if directory {
                                std::fs::create_dir(&destination)?;
                            } else {
                                std::fs::OpenOptions::new()
                                    .create_new(true)
                                    .write(true)
                                    .open(&destination)?;
                            }
                            Ok(FileOperation::Created(destination, directory))
                        } else if let Some(name) = name {
                            let destination = files::child_path(
                                path.parent().ok_or_else(|| {
                                    anyhow::anyhow!("Cannot rename a filesystem root")
                                })?,
                                &name,
                            )?;
                            if destination.exists() {
                                anyhow::bail!("A file or folder with that name already exists");
                            }
                            std::fs::rename(&path, &destination)?;
                            Ok(FileOperation::Renamed(path, destination))
                        } else {
                            trash::delete(&path)?;
                            Ok(FileOperation::Deleted(path))
                        }
                    })()
                    .map_err(|e: anyhow::Error| format!("{e:#}")),
                )
            });
        }
    }
    pub(super) fn language_dialog(&mut self, ctx: &egui::Context) {
        let Some((method, result)) = self.language_result.clone() else {
            return;
        };
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(if method == "textDocument/completion" {
            "Completion"
        } else {
            "Hover"
        })
        .id(Id::new("language-result"))
        .default_width(520.0)
        .open(&mut open)
        .show(ctx, |ui| {
            if result.is_null() {
                ui.label("The server returned no information.");
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    if method == "textDocument/completion" {
                        let items = result.as_array().or_else(|| result["items"].as_array());
                        if let Some(items) = items {
                            for item in items.iter().take(100) {
                                if ui
                                    .button(item["label"].as_str().unwrap_or("Completion"))
                                    .clicked()
                                {
                                    chosen = Some(item.clone());
                                }
                                if let Some(detail) = item["detail"].as_str() {
                                    ui.label(RichText::new(detail).size(10.0).color(theme::MUTED));
                                }
                            }
                        }
                    } else {
                        let contents = &result["contents"];
                        fn text(value: &Value) -> String {
                            if let Some(s) = value.as_str() {
                                s.into()
                            } else if let Some(s) = value["value"].as_str() {
                                s.into()
                            } else if let Some(a) = value.as_array() {
                                a.iter().map(text).collect::<Vec<_>>().join("\n\n")
                            } else {
                                value.to_string()
                            }
                        }
                        ui.label(RichText::new(text(contents)).monospace().size(12.0));
                    }
                });
        });
        if let Some(item) = chosen {
            if item["insertTextFormat"] == 2
                || item["additionalTextEdits"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty())
            {
                self.log("This completion requires snippets or additional edits, which this version does not apply.");
            } else if let Some(index) = self.active_index() {
                let tab = &mut self.tabs[index];
                if !self
                    .request_document
                    .is_some_and(|(_, id, rev)| id == tab.id && rev == tab.doc.revision())
                {
                    self.log("Document changed. Request completion again.");
                } else {
                    let edit = &item["textEdit"];
                    let text = edit["newText"]
                        .as_str()
                        .or_else(|| item["insertText"].as_str())
                        .or_else(|| item["label"].as_str())
                        .unwrap_or("");
                    let range = if edit["range"].is_object() {
                        Some(&edit["range"])
                    } else if edit["replace"].is_object() {
                        Some(&edit["replace"])
                    } else {
                        None
                    };
                    let range = if let Some(range) = range {
                        let at = |v: &Value| {
                            lsp::char_index(
                                tab.doc.rope(),
                                v["line"].as_u64().unwrap_or(0) as usize,
                                v["character"].as_u64().unwrap_or(0) as usize,
                            )
                        };
                        at(&range["start"])..at(&range["end"])
                    } else {
                        let end = tab.doc.selection.head;
                        let mut start = end;
                        while start > 0
                            && (tab.doc.rope().char(start - 1).is_alphanumeric()
                                || tab.doc.rope().char(start - 1) == '_')
                        {
                            start -= 1;
                        }
                        start..end
                    };
                    if range.start <= range.end {
                        tab.doc.replace(range, text);
                        tab.views[self.focused_pane].reveal = true;
                        tab.views[self.focused_pane].focus = true;
                    }
                    open = false;
                }
            }
        }
        if !open {
            self.language_result = None;
        }
    }
}
