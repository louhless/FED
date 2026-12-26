#[path = "rewind.rs"]
mod rewind;
#[path = "views.rs"]
mod views;

use crate::{
    highlighting::{self, Service},
    jobs::{FileOperation, Jobs, Message, SearchResult},
};
use egui::{Color32, Id, Key, RichText, Ui};
use fed_config::Settings;
use fed_core::{
    Document, Selection,
    files::{self, Entry, Fingerprint},
};
use fed_language::{
    Language,
    lsp::{self, Client},
    syntax::Token,
};
use fed_terminal::Terminal;
use fed_ui::{
    editor::{self, EditorView},
    theme,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

struct Tab {
    id: u64,
    title: String,
    path: Option<PathBuf>,
    doc: Document,
    fingerprint: Option<Fingerprint>,
    language: Language,
    views: [EditorView; 2],
    syntax: Service,
    spans: Vec<(Range<usize>, Token)>,
    highlight_requested: Option<(u64, Range<usize>)>,
    last_edit: Instant,
    last_revision: u64,
    lsp_revision: Option<u64>,
    saving: bool,
    autosave_blocked: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Activity {
    Explorer,
    Search,
    Git,
    Extensions,
}
#[derive(Clone, Copy, PartialEq)]
enum Bottom {
    Terminal,
    Problems,
    Output,
    Search,
}
#[derive(Clone)]
enum Confirm {
    Close(u64),
    Quit,
    Delete(PathBuf),
    Create(PathBuf, bool),
    Rename(PathBuf),
}
#[derive(Clone, Copy)]
enum Action {
    Rewind,
    Demo,
    New,
    Open,
    Folder,
    Save,
    SaveAs,
    Find,
    Goto,
    Sidebar,
    Terminal,
    Split,
    Settings,
    Palette,
    LanguageServices,
    Close,
}

pub struct Fed {
    rewind: Option<rewind::Rewind>,
    settings: Settings,
    settings_path: PathBuf,
    settings_open: bool,
    settings_dirty: bool,
    config_writable: bool,
    jobs: Jobs,
    messages: mpsc::Receiver<Message>,
    tabs: Vec<Tab>,
    active: u64,
    focused_document: u64,
    focused_pane: usize,
    secondary: Option<u64>,
    next_id: u64,
    workspace: Option<PathBuf>,
    directories: HashMap<PathBuf, Option<Vec<Entry>>>,
    expanded: HashSet<PathBuf>,
    activity: Activity,
    bottom: Bottom,
    panel_open: bool,
    terminals: Vec<Terminal>,
    terminal_index: usize,
    terminal_starting: bool,
    terminal_focus: bool,
    branch: String,
    git_status: String,
    output: VecDeque<String>,
    status: String,
    window_title: String,
    busy: usize,
    confirm: Option<Confirm>,
    name_input: String,
    close_after_save: Option<u64>,
    allow_close: bool,
    find_open: bool,
    find_focus: bool,
    find: String,
    replacement: String,
    match_case: bool,
    goto_open: bool,
    goto: String,
    palette_open: bool,
    palette_focus: bool,
    palette_query: String,
    workspace_query: String,
    search_generation: u64,
    search_results: Vec<SearchResult>,
    pending_location: Option<(PathBuf, usize, usize, bool)>,
    lsp: Option<Client>,
    lsp_status: String,
    diagnostics: HashMap<String, Vec<Value>>,
    language_result: Option<(String, Value)>,
    request_document: Option<(u64, u64, u64)>,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    started: Instant,
}

impl Fed {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: crate::launch::LaunchOptions) -> Self {
        let settings_path = Settings::path();
        let loaded = Settings::load(&settings_path);
        let config_writable = loaded.is_ok();
        let (settings, error) = match loaded {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(format!("{e:#}"))),
        };
        theme::apply(&cc.egui_ctx, &settings);
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("custom-editor".into()),
            fonts.families[&egui::FontFamily::Monospace].clone(),
        );
        cc.egui_ctx.set_fonts(fonts);
        let (tx, messages) = mpsc::channel();
        let mut app = Self {
            rewind: None,
            jobs: Jobs {
                tx,
                ctx: cc.egui_ctx.clone(),
            },
            messages,
            settings,
            settings_path,
            settings_open: false,
            settings_dirty: false,
            config_writable,
            tabs: Vec::new(),
            active: 0,
            focused_document: 0,
            focused_pane: 0,
            secondary: None,
            next_id: 1,
            workspace: None,
            directories: HashMap::new(),
            expanded: HashSet::new(),
            activity: Activity::Explorer,
            bottom: Bottom::Terminal,
            panel_open: false,
            terminals: Vec::new(),
            terminal_index: 0,
            terminal_starting: false,
            terminal_focus: false,
            branch: String::new(),
            git_status: String::new(),
            output: VecDeque::new(),
            status: "Ready".into(),
            window_title: String::new(),
            busy: 0,
            confirm: None,
            name_input: String::new(),
            close_after_save: None,
            allow_close: false,
            find_open: false,
            find_focus: false,
            find: String::new(),
            replacement: String::new(),
            match_case: true,
            goto_open: false,
            goto: String::new(),
            palette_open: false,
            palette_focus: false,
            palette_query: String::new(),
            workspace_query: String::new(),
            search_generation: 0,
            search_results: Vec::new(),
            pending_location: None,
            lsp: None,
            lsp_status: "Language services off".into(),
            diagnostics: HashMap::new(),
            language_result: None,
            request_document: None,
            screenshot: launch.screenshot,
            screenshot_requested: false,
            started: Instant::now(),
        };
        if let Some(error) = error {
            app.log(error);
        }
        if let Some(steps) = launch.demo {
            app.rewind_demo(steps);
        }
        for path in launch.paths {
            if path.is_dir() {
                app.open_workspace(path);
            } else {
                app.open_file(path);
            }
        }
        if app.settings.font_family != "Bundled Mono" {
            app.load_font(app.settings.font_family.clone());
        }
        app
    }
    fn log(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = message.clone();
        self.output.push_back(message);
        if self.output.len() > 500 {
            self.output.pop_front();
        }
    }
    fn active_index(&self) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == self.focused_document)
    }
    fn new_document(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            title: format!("Untitled {id}"),
            path: None,
            doc: Document::default(),
            fingerprint: None,
            language: Language::PlainText,
            views: [EditorView::focused(), EditorView::default()],
            syntax: Service::new(Language::PlainText, self.jobs.ctx.clone()),
            spans: Vec::new(),
            highlight_requested: None,
            last_edit: Instant::now(),
            last_revision: 0,
            lsp_revision: None,
            saving: false,
            autosave_blocked: false,
        });
        self.active = id;
        self.focused_document = id;
        self.focused_pane = 0;
    }
    fn open_file(&mut self, path: PathBuf) {
        // Canonicalization happens on the worker; duplicates are resolved when the load completes.
        self.busy += 1;
        self.jobs.open(path);
        self.status = "Opening file…".into();
    }
    fn open_workspace(&mut self, path: PathBuf) {
        let path = match path.canonicalize() {
            Ok(path) => path,
            Err(error) => {
                self.log(error.to_string());
                return;
            }
        };
        self.lsp = None;
        self.lsp_status = "Language services off".into();
        self.diagnostics.clear();
        for tab in &mut self.tabs {
            tab.lsp_revision = None;
        }
        self.workspace = Some(path.clone());
        self.directories.clear();
        self.expanded.clear();
        self.expanded.insert(path.clone());
        self.list(path.clone());
        self.jobs.git(path);
        self.settings.sidebar_visible = true;
        self.activity = Activity::Explorer;
    }
    fn list(&mut self, path: PathBuf) {
        self.directories.insert(path.clone(), None);
        self.jobs.list(path);
    }
    fn refresh(&mut self) {
        let paths: Vec<_> = self.expanded.iter().cloned().collect();
        for path in paths {
            self.list(path);
        }
        if let Some(root) = &self.workspace {
            self.jobs.git(root.clone());
        }
    }
    fn save(&mut self, id: u64, save_as: bool) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if tab.saving {
            return;
        }
        if save_as || tab.path.is_none() {
            tab.saving = true;
            self.jobs.save_dialog(
                id,
                tab.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| tab.title.clone()),
                self.workspace.clone(),
            );
        } else {
            let path = tab.path.clone().unwrap();
            self.save_to(id, path, false);
        }
    }
    fn save_to(&mut self, id: u64, path: PathBuf, from_dialog: bool) {
        if self
            .tabs
            .iter()
            .any(|t| t.id != id && t.path.as_ref() == Some(&path))
        {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.saving = false;
            }
            self.log("This destination is already open in another tab. Close that tab first.");
            return;
        }
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        tab.saving = true;
        let text = tab.doc.rope().clone();
        let bom = tab.doc.bom;
        let state = tab.doc.state_id();
        let expected = if tab.path.as_ref() == Some(&path) {
            tab.fingerprint.clone()
        } else {
            None
        };
        self.busy += 1;
        self.jobs.spawn("save", move || {
            let result = (|| {
                let expected = if from_dialog && expected.is_none() && path.exists() {
                    Some(files::fingerprint(&path)?)
                } else {
                    expected
                };
                files::save(&path, &text, bom, expected.as_ref())
            })()
            .map_err(|e: anyhow::Error| format!("{e:#}"));
            Message::Saved {
                id,
                state,
                path,
                result,
            }
        });
    }
    fn close_tab(&mut self, id: u64) {
        if self.tabs.iter().any(|t| t.id == id && t.saving) {
            self.log("Wait for this file to finish saving before closing it.");
            return;
        }
        if self.tabs.iter().any(|t| t.id == id && t.doc.is_dirty()) {
            self.confirm = Some(Confirm::Close(id));
        } else {
            self.remove_tab(id);
        }
    }
    fn remove_tab(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter().find(|t| t.id == id)
            && let (Some(client), Some(path)) = (&self.lsp, &tab.path)
            && let Ok(uri) = lsp::file_uri(path)
        {
            client.close(&uri);
        }
        let index = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        self.tabs.retain(|t| t.id != id);
        if self.active == id {
            self.active = self
                .tabs
                .get(index.min(self.tabs.len().saturating_sub(1)))
                .map_or(0, |t| t.id);
        }
        if self.secondary == Some(id) {
            self.secondary = None;
        }
        if self.focused_document == id {
            self.focused_document = self.active;
            self.focused_pane = 0;
        }
    }
    fn start_terminal(&mut self) {
        self.panel_open = true;
        self.bottom = Bottom::Terminal;
        if self.terminal_starting {
            return;
        }
        self.terminal_starting = true;
        self.jobs.terminal(
            self.workspace
                .clone()
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
        );
    }
    fn start_language_services(&mut self) {
        self.lsp = None;
        self.diagnostics.clear();
        for tab in &mut self.tabs {
            tab.lsp_revision = None;
        }
        let Some(root) = &self.workspace else {
            self.log("Open a Cargo workspace folder before starting rust-analyzer.");
            return;
        };
        let ctx = self.jobs.ctx.clone();
        match Client::start(root, Arc::new(move || ctx.request_repaint())) {
            Ok(client) => {
                self.lsp = Some(client);
                self.lsp_status = "Starting rust-analyzer…".into();
            }
            Err(error) => self.log(error.to_string()),
        }
    }
    fn action(&mut self, action: Action) {
        match action {
            Action::Rewind => self.open_rewind(),
            Action::Demo => self.rewind_demo(3),
            Action::New => self.new_document(),
            Action::Open => self.jobs.open_dialog(),
            Action::Folder => self.jobs.folder_dialog(),
            Action::Save => self.save(self.focused_document, false),
            Action::SaveAs => self.save(self.focused_document, true),
            Action::Find => {
                self.find_open = !self.find_open;
                self.find_focus = self.find_open;
            }
            Action::Goto => {
                self.goto_open = true;
                self.goto.clear();
            }
            Action::Sidebar => {
                self.settings.sidebar_visible = !self.settings.sidebar_visible;
                self.persist_settings();
            }
            Action::Terminal => {
                if self.terminals.is_empty() {
                    self.start_terminal();
                } else {
                    self.panel_open = !self.panel_open;
                    self.bottom = Bottom::Terminal;
                    self.terminal_focus = true;
                }
            }
            Action::Split => {
                self.secondary = if self.secondary.is_some() {
                    None
                } else {
                    Some(self.active)
                };
            }
            Action::Settings => self.settings_open = !self.settings_open,
            Action::Palette => {
                self.palette_open = true;
                self.palette_focus = true;
                self.palette_query.clear();
            }
            Action::LanguageServices => self.start_language_services(),
            Action::Close => self.close_tab(self.focused_document),
        }
    }
    fn persist_settings(&mut self) {
        if !self.config_writable {
            self.log("Settings were not overwritten because the existing settings file is invalid. Repair it before saving preferences.");
            return;
        }
        let settings = self.settings.clone();
        let path = self.settings_path.clone();
        self.jobs.spawn("settings", move || {
            Message::SettingsSaved(settings.save(&path).map_err(|e| format!("{e:#}")))
        });
        theme::apply(&self.jobs.ctx, &self.settings);
    }
    fn load_font(&mut self, path: String) {
        self.jobs.spawn("font", move || {
            Message::Font(
                (|| {
                    let bytes = std::fs::read(&path)?;
                    ttf_parser::Face::parse(&bytes, 0).map_err(|_| {
                        anyhow::anyhow!("The font file is not a valid TTF/OTF font")
                    })?;
                    Ok((path, bytes))
                })()
                .map_err(|e: anyhow::Error| e.to_string()),
            )
        });
    }
    fn messages(&mut self) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Opened(result) => {
                    self.busy = self.busy.saturating_sub(1);
                    match result {
                        Ok(file) => {
                            if let Some(tab) = self
                                .tabs
                                .iter_mut()
                                .find(|t| t.path.as_ref() == Some(&file.path))
                            {
                                self.active = tab.id;
                                tab.views[0].focus = true;
                                self.focused_document = tab.id;
                                self.focused_pane = 0;
                            } else {
                                let id = self.next_id;
                                self.next_id += 1;
                                let language = Language::detect(&file.path);
                                let mut doc = Document::from_rope(file.text);
                                doc.bom = file.bom;
                                self.tabs.push(Tab {
                                    id,
                                    title: file
                                        .path
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned(),
                                    path: Some(file.path),
                                    doc,
                                    fingerprint: Some(file.fingerprint),
                                    language,
                                    views: [EditorView::focused(), EditorView::default()],
                                    syntax: Service::new(language, self.jobs.ctx.clone()),
                                    spans: Vec::new(),
                                    highlight_requested: None,
                                    last_edit: Instant::now() - Duration::from_secs(1),
                                    last_revision: 0,
                                    lsp_revision: None,
                                    saving: false,
                                    autosave_blocked: false,
                                });
                                self.active = id;
                                self.focused_document = id;
                                self.focused_pane = 0;
                            }
                            self.status = "File opened".into();
                            self.apply_pending_location();
                        }
                        Err(error) => self.log(error),
                    }
                }
                Message::OpenPaths(paths) => {
                    for path in paths {
                        self.open_file(path);
                    }
                }
                Message::Folder(Some(path)) => self.open_workspace(path),
                Message::Folder(None) => {}
                Message::Listed(path, result) => match result {
                    Ok(entries) => {
                        self.directories.insert(path, Some(entries));
                    }
                    Err(error) => {
                        self.directories.insert(path, Some(Vec::new()));
                        self.log(error);
                    }
                },
                Message::Saved {
                    id,
                    state,
                    path,
                    result,
                } => {
                    self.busy = self.busy.saturating_sub(1);
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.saving = false;
                    }
                    match result {
                        Ok(fingerprint) => {
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                                if tab.path.as_ref() != Some(&path) {
                                    if let (Some(client), Some(old)) = (&self.lsp, &tab.path)
                                        && let Ok(uri) = lsp::file_uri(old)
                                    {
                                        client.close(&uri);
                                    }
                                    tab.lsp_revision = None;
                                    tab.language = Language::detect(&path);
                                    tab.syntax = Service::new(tab.language, self.jobs.ctx.clone());
                                    tab.highlight_requested = None;
                                }
                                tab.path = Some(path.clone());
                                tab.title = path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned();
                                tab.fingerprint = Some(fingerprint);
                                tab.doc.mark_saved(state);
                                if let (Some(client), Ok(uri)) = (&self.lsp, lsp::file_uri(&path)) {
                                    client.notify(
                                        "textDocument/didSave",
                                        json!({"textDocument":{"uri":uri}}),
                                    );
                                }
                            }
                            self.log(format!(
                                "Saved {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ));
                            if self.close_after_save == Some(id) {
                                self.close_after_save = None;
                                if self.tabs.iter().any(|t| t.id == id && !t.doc.is_dirty()) {
                                    self.remove_tab(id);
                                }
                            }
                            self.refresh();
                        }
                        Err(error) => {
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                                tab.autosave_blocked = true;
                            }
                            self.close_after_save = None;
                            self.log(error);
                        }
                    }
                }
                Message::SaveTarget { id, path } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.saving = false;
                    }
                    if let Some(path) = path {
                        self.save_to(id, path, true);
                    } else {
                        self.close_after_save = None;
                    }
                }
                Message::Terminal(result) => {
                    self.terminal_starting = false;
                    match result {
                        Ok(terminal) => {
                            self.terminals.push(terminal);
                            self.terminal_index = self.terminals.len() - 1;
                            self.terminal_focus = true;
                        }
                        Err(error) => self.log(error),
                    }
                }
                Message::FileOperation(result) => match result {
                    Ok(operation) => {
                        match operation {
                            FileOperation::Created(path, false) => self.open_file(path),
                            FileOperation::Created(_, true) => {}
                            FileOperation::Renamed(old, new) => {
                                for tab in &mut self.tabs {
                                    if let Some(old_path) = &tab.path
                                        && let Some(path) =
                                            files::relocated_path(old_path, &old, &new)
                                    {
                                        if let (Some(client), Ok(uri)) =
                                            (&self.lsp, lsp::file_uri(old_path))
                                        {
                                            client.close(&uri);
                                        }
                                        tab.title = path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned();
                                        tab.language = Language::detect(&path);
                                        tab.path = Some(path);
                                        tab.lsp_revision = None;
                                        tab.syntax =
                                            Service::new(tab.language, self.jobs.ctx.clone());
                                        tab.highlight_requested = None;
                                    }
                                }
                            }
                            FileOperation::Deleted(path) => {
                                for tab in &mut self.tabs {
                                    if tab.path.as_ref().is_some_and(|p| p.starts_with(&path)) {
                                        if let (Some(client), Some(path)) = (&self.lsp, &tab.path)
                                            && let Ok(uri) = lsp::file_uri(path)
                                        {
                                            client.close(&uri);
                                        }
                                        tab.path = None;
                                        tab.fingerprint = None;
                                        tab.doc.mark_unsaved();
                                        tab.lsp_revision = None;
                                    }
                                }
                            }
                        }
                        self.refresh();
                        self.status = "Explorer updated".into();
                    }
                    Err(error) => self.log(error),
                },
                Message::Git { branch, status } => {
                    self.branch = branch;
                    self.git_status = status;
                }
                Message::Search {
                    generation,
                    results,
                } => {
                    if generation == self.search_generation {
                        self.search_results = results;
                        self.status = format!(
                            "{} search results (maximum 1000)",
                            self.search_results.len()
                        );
                    }
                }
                Message::SettingsSaved(Err(error)) => self.log(error),
                Message::SettingsSaved(Ok(())) => {}
                Message::Captured(Ok(())) => {
                    self.allow_close = true;
                    self.jobs
                        .ctx
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Message::Captured(Err(error)) => self.log(error),
                Message::Font(result) => match result {
                    Ok((path, bytes)) => {
                        let mut fonts = egui::FontDefinitions::default();
                        fonts.font_data.insert(
                            "custom-editor".into(),
                            Arc::new(egui::FontData::from_owned(bytes)),
                        );
                        fonts.families.insert(
                            egui::FontFamily::Name("custom-editor".into()),
                            std::iter::once("custom-editor".into())
                                .chain(fonts.families[&egui::FontFamily::Monospace].iter().cloned())
                                .collect(),
                        );
                        self.jobs.ctx.set_fonts(fonts);
                        self.settings.font_family = path;
                        self.persist_settings();
                    }
                    Err(error) if error == "Font selection cancelled" => {}
                    Err(error) => {
                        self.settings.font_family = "Bundled Mono".into();
                        self.log(error);
                    }
                },
            }
        }
    }
    fn apply_pending_location(&mut self) {
        let Some((path, line, col, utf16)) = self.pending_location.clone() else {
            return;
        };
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|t| t.path.as_ref() == Some(&path))
        {
            let at = if utf16 {
                lsp::char_index(tab.doc.rope(), line, col)
            } else {
                tab.doc.index(line, col)
            };
            tab.doc.set_cursor(at, false);
            tab.views[0].focus = true;
            tab.views[0].reveal = true;
            self.active = tab.id;
            self.focused_document = tab.id;
            self.focused_pane = 0;
            self.pending_location = None;
        }
    }
    fn jump(&mut self, path: PathBuf, line: usize, column: usize, utf16: bool) {
        self.pending_location = Some((path.clone(), line, column, utf16));
        if self.tabs.iter().any(|t| t.path.as_ref() == Some(&path)) {
            self.apply_pending_location();
        } else {
            self.open_file(path);
        }
    }
    fn background(&mut self) {
        let now = Instant::now();
        let mut logs = Vec::new();
        let mut autosave = Vec::new();
        for tab in &mut self.tabs {
            if tab.doc.revision() != tab.last_revision {
                tab.last_revision = tab.doc.revision();
                tab.last_edit = now;
                tab.autosave_blocked = false;
                tab.spans.clear();
            }
            while let Ok(highlight) = tab.syntax.results.try_recv() {
                if highlight.revision == tab.doc.revision() {
                    tab.spans = highlight.spans;
                }
                if let Some(error) = highlight.error {
                    logs.push(error);
                }
                let _ = highlight.range;
            }
            let visible = if self.secondary == Some(tab.id) {
                if self.active == tab.id {
                    tab.views[0]
                        .visible_bytes
                        .start
                        .min(tab.views[1].visible_bytes.start)
                        ..tab.views[0]
                            .visible_bytes
                            .end
                            .max(tab.views[1].visible_bytes.end)
                } else {
                    tab.views[1].visible_bytes.clone()
                }
            } else {
                tab.views[0].visible_bytes.clone()
            };
            let padding = 4096;
            let start = tab.doc.rope().byte_to_char(
                visible
                    .start
                    .min(tab.doc.rope().len_bytes())
                    .saturating_sub(padding),
            );
            let end = tab
                .doc
                .rope()
                .byte_to_char((visible.end + padding).min(tab.doc.rope().len_bytes()));
            let range = tab.doc.rope().char_to_byte(start)..tab.doc.rope().char_to_byte(end);
            let request = (tab.doc.revision(), range.clone());
            if tab.highlight_requested.as_ref() != Some(&request)
                && now.duration_since(tab.last_edit) > Duration::from_millis(80)
                && tab
                    .syntax
                    .requests
                    .try_send(highlighting::Request {
                        revision: tab.doc.revision(),
                        text: tab.doc.rope().clone(),
                        range,
                    })
                    .is_ok()
            {
                tab.highlight_requested = Some(request);
            }
            if let (Some(client), Some(path)) = (&self.lsp, &tab.path)
                && tab.language == Language::Rust
                && tab.doc.rope().len_bytes() <= 1024 * 1024
                && tab.lsp_revision != Some(tab.doc.revision())
                && now.duration_since(tab.last_edit) > Duration::from_millis(350)
                && let Ok(uri) = lsp::file_uri(path)
            {
                let text = tab.doc.rope().to_string();
                if tab.lsp_revision.is_none() {
                    client.open(&uri, &text, tab.doc.revision() as i64);
                } else {
                    client.change(&uri, &text, tab.doc.revision() as i64);
                }
                tab.lsp_revision = Some(tab.doc.revision());
            }
            if self.settings.autosave
                && self.rewind.as_ref().is_none_or(|r| r.id != tab.id)
                && tab.doc.is_dirty()
                && tab.path.is_some()
                && !tab.saving
                && !tab.autosave_blocked
                && now.duration_since(tab.last_edit) > Duration::from_secs(2)
            {
                autosave.push(tab.id);
            }
        }
        for log in logs {
            self.log(log);
        }
        for id in autosave {
            self.save(id, false);
        }
        let mut events = Vec::new();
        if let Some(client) = &self.lsp {
            while let Ok(event) = client.events.try_recv() {
                events.push(event);
            }
        }
        for event in events {
            match event {
                lsp::Event::Status(status) => self.lsp_status = status,
                lsp::Event::Error(error) => {
                    self.lsp_status = "Language server error — see Output".into();
                    self.log(error);
                }
                lsp::Event::Diagnostics(params) => {
                    if let Some(uri) = params["uri"].as_str() {
                        let fresh = params["version"].as_u64().is_none_or(|version| {
                            self.tabs.iter().any(|t| {
                                t.path
                                    .as_ref()
                                    .and_then(|p| lsp::file_uri(p).ok())
                                    .as_deref()
                                    == Some(uri)
                                    && t.doc.revision() == version
                            })
                        });
                        if fresh {
                            self.diagnostics.insert(
                                uri.into(),
                                params["diagnostics"]
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default(),
                            );
                        }
                    }
                }
                lsp::Event::Response {
                    request_id,
                    method,
                    result,
                } => {
                    let current = self.request_document.is_some_and(|(request, id, rev)| {
                        request == request_id
                            && self
                                .tabs
                                .iter()
                                .any(|t| t.id == id && t.doc.revision() == rev)
                    });
                    if !current {
                        continue;
                    }
                    if method == "textDocument/definition" {
                        let location = if let Some(array) = result.as_array() {
                            array.first().cloned().unwrap_or(Value::Null)
                        } else {
                            result
                        };
                        let uri = location["uri"]
                            .as_str()
                            .or_else(|| location["targetUri"].as_str());
                        if let Some(uri) = uri {
                            if let Ok(path) = lsp::uri_path(uri) {
                                let range = if location["range"].is_object() {
                                    &location["range"]
                                } else {
                                    &location["targetSelectionRange"]
                                };
                                self.jump(
                                    path,
                                    range["start"]["line"].as_u64().unwrap_or(0) as usize,
                                    range["start"]["character"].as_u64().unwrap_or(0) as usize,
                                    true,
                                );
                            }
                        } else {
                            self.log("No definition returned");
                        }
                    } else {
                        self.language_result = Some((method, result));
                    }
                }
            }
        }
        let mut terminal_messages = Vec::new();
        for terminal in &self.terminals {
            while let Ok(error) = terminal.errors.try_recv() {
                terminal_messages.push(error);
            }
        }
        for message in terminal_messages {
            self.log(message);
        }
    }
    fn language_request(&mut self, method: &'static str) {
        let Some(index) = self.active_index() else {
            return;
        };
        let tab = &mut self.tabs[index];
        let (Some(client), Some(path)) = (&self.lsp, &tab.path) else {
            self.log("Start Rust language services from the command palette first.");
            return;
        };
        if tab.language != Language::Rust || tab.doc.rope().len_bytes() > 1024 * 1024 {
            self.log("Language assistance currently supports Rust files up to 1 MiB.");
            return;
        }
        let Ok(uri) = lsp::file_uri(path) else {
            return;
        };
        let text = tab.doc.rope().to_string();
        if tab.lsp_revision.is_none() {
            client.open(&uri, &text, tab.doc.revision() as i64);
        } else if tab.lsp_revision != Some(tab.doc.revision()) {
            client.change(&uri, &text, tab.doc.revision() as i64);
        }
        tab.lsp_revision = Some(tab.doc.revision());
        let request=client.request(method,json!({"textDocument":{"uri":uri},"position":lsp::position(tab.doc.rope(),tab.doc.selection.head)}));
        self.request_document = Some((request, tab.id, tab.doc.revision()));
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let mut action = None;
        let mut request = None;
        ctx.input_mut(|input| {
            let command = egui::Modifiers::COMMAND;
            for (name, key, act) in [
                ("new", Key::N, Action::New),
                ("open", Key::O, Action::Open),
                ("save", Key::S, Action::Save),
                ("find", Key::F, Action::Find),
                ("goto", Key::G, Action::Goto),
                ("sidebar", Key::B, Action::Sidebar),
            ] {
                let configured = self
                    .settings
                    .shortcuts
                    .get(name)
                    .and_then(|value| Key::from_name(value))
                    .unwrap_or(key);
                if input.consume_key(command, configured) {
                    action = Some(act);
                }
            }
            if input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::S) {
                action = Some(Action::SaveAs);
            }
            if input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::O) {
                action = Some(Action::Folder);
            }
            if input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::P) {
                action = Some(Action::Palette);
            }
            if input.consume_key(command | egui::Modifiers::SHIFT, Key::R) {
                action = Some(Action::Rewind);
            }
            if input.consume_key(command, Key::Backtick) {
                action = Some(Action::Terminal);
            }
            if input.consume_key(command, Key::Backslash) {
                action = Some(Action::Split);
            }
            if input.consume_key(command, Key::Comma) {
                action = Some(Action::Settings);
            }
            if input.consume_key(command, Key::W) {
                action = Some(Action::Close);
            }
            if input.consume_key(command, Key::Space) {
                request = Some("textDocument/completion");
            }
            if input.consume_key(egui::Modifiers::NONE, Key::F12) {
                request = Some("textDocument/definition");
            }
            if input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::H) {
                request = Some("textDocument/hover");
            }
        });
        if let Some(action) = action {
            self.action(action);
        }
        if let Some(request) = request {
            self.language_request(request);
        }
    }
}

impl eframe::App for Fed {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = theme::palette(&self.settings);
        self.messages();
        self.background();
        if self.confirm.is_none() && self.rewind.is_none() {
            self.shortcuts(&ctx);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.tabs.iter().any(|t| t.doc.is_dirty() || t.saving)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Confirm::Quit);
        }
        if self.rewind.is_some() && self.confirm.is_none() {
            self.rewind_view(ui);
        } else {
            egui::Panel::top("top")
                .exact_size(46.0)
                .frame(
                    egui::Frame::new()
                        .fill(palette.surface)
                        .inner_margin(egui::Margin::symmetric(4, 4)),
                )
                .show(ui, |ui| self.header(ui));
            egui::Panel::bottom("status")
                .exact_size(28.0)
                .frame(egui::Frame::new().fill(palette.surface))
                .show(ui, |ui| self.status_bar(ui));
            egui::Panel::left("activity")
                .exact_size(47.0)
                .resizable(false)
                .frame(egui::Frame::new().fill(palette.background))
                .show(ui, |ui| self.activity_bar(ui));
            if self.settings.sidebar_visible {
                egui::Panel::left("sidebar")
                    .default_size(248.0)
                    .min_size(170.0)
                    .max_size(500.0)
                    .frame(
                        egui::Frame::new()
                            .fill(palette.surface)
                            .inner_margin(egui::Margin::symmetric(12, 14)),
                    )
                    .show(ui, |ui| self.sidebar(ui));
            }
            if self.panel_open {
                egui::Panel::bottom("bottom-panel")
                    .resizable(true)
                    .default_size(230.0)
                    .min_size(100.0)
                    .max_size(600.0)
                    .frame(
                        egui::Frame::new()
                            .fill(palette.background)
                            .inner_margin(egui::Margin::symmetric(12, 8)),
                    )
                    .show(ui, |ui| self.bottom_panel(ui));
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(palette.background))
                .show(ui, |ui| {
                    if self.tabs.is_empty() {
                        self.welcome(ui);
                        return;
                    }
                    self.tab_strip(ui);
                    ui.separator();
                    if self.find_open {
                        self.find_bar(ui);
                        ui.separator();
                    }
                    if let Some(secondary) = self.secondary {
                        let active = self.active;
                        ui.columns(2, |columns| {
                            self.editor(&mut columns[0], active, 0);
                            self.editor(&mut columns[1], secondary, 1);
                        });
                    } else {
                        self.editor(ui, self.active, 0);
                    }
                });
            self.dialogs(&ctx);
        }
        // Capture the actual client framebuffer: no OS chrome or hardware pointer.
        // PNG encoding runs off the UI thread, and completion closes the capture run.
        if self.screenshot_requested {
            let capture = ctx.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = capture
                && let Some(path) = self.screenshot.take()
            {
                self.jobs.spawn("screenshot", move || {
                    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                    Message::Captured(
                        image::save_buffer_with_format(
                            path,
                            &bytes,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                            image::ImageFormat::Png,
                        )
                        .map_err(|error| format!("Cannot save screenshot: {error}")),
                    )
                });
            }
        } else if self.screenshot.is_some() {
            if self.busy == 0
                && self.rewind.as_ref().is_none_or(|r| r.loaded())
                && self.started.elapsed() >= Duration::from_secs(3)
            {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // Only edited buffers need debounce timers; idle windows do not continuously repaint.
        if self.tabs.iter().any(|t| {
            t.doc.revision() != t.last_revision
                || t.last_edit.elapsed()
                    < Duration::from_secs(if self.settings.autosave { 3 } else { 1 })
        }) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let title = self
            .active_index()
            .map(|i| {
                format!(
                    "{}{} — FED — Fast Editor :D · {}",
                    if self.tabs[i].doc.is_dirty() {
                        "● "
                    } else {
                        ""
                    },
                    self.tabs[i].title,
                    crate::RELEASE_LABEL
                )
            })
            .unwrap_or_else(|| format!("FED — Fast Editor :D · {}", crate::RELEASE_LABEL));
        if title != self.window_title {
            self.window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }
}
