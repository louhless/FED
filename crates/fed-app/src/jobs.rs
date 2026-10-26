use fed_core::files::{self, Entry, Fingerprint, LoadedFile};
use fed_terminal::Terminal;
use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, mpsc},
};

pub type Outcome<T> = Result<T, String>;

pub enum Message {
    Opened(Outcome<LoadedFile>),
    OpenPaths(Vec<PathBuf>),
    Folder(Option<PathBuf>),
    Listed(PathBuf, Outcome<Vec<Entry>>),
    Saved {
        id: u64,
        state: u64,
        path: PathBuf,
        result: Outcome<Fingerprint>,
    },
    SaveTarget {
        id: u64,
        path: Option<PathBuf>,
    },
    Terminal(Outcome<Terminal>),
    FileOperation(Outcome<FileOperation>),
    Git {
        branch: String,
        status: String,
    },
    Search {
        generation: u64,
        results: Vec<SearchResult>,
    },
    SettingsSaved(Outcome<()>),
    Captured(Outcome<()>),
    Font(Outcome<(String, Vec<u8>)>),
}

pub enum FileOperation {
    Created(PathBuf, bool),
    Renamed(PathBuf, PathBuf),
    Deleted(PathBuf),
}
#[derive(Clone)]
pub struct SearchResult {
    pub path: PathBuf,
    pub line: usize,
    pub preview: String,
}

#[derive(Clone)]
pub struct Jobs {
    pub tx: mpsc::Sender<Message>,
    pub ctx: egui::Context,
}
impl Jobs {
    pub fn spawn(&self, name: &str, work: impl FnOnce() -> Message + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        if let Err(error) = std::thread::Builder::new()
            .name(format!("fed-{name}"))
            .spawn(move || {
                let message = work();
                let _ = tx.send(message);
                ctx.request_repaint();
            })
        {
            let _ = self.tx.send(Message::SettingsSaved(Err(error.to_string())));
            self.ctx.request_repaint();
        }
    }
    pub fn open(&self, path: PathBuf) {
        self.spawn("open", move || {
            Message::Opened(files::load(&path).map_err(|e| format!("{e:#}")))
        });
    }
    pub fn list(&self, path: PathBuf) {
        self.spawn("explorer", move || {
            Message::Listed(
                path.clone(),
                files::list_directory(&path).map_err(|e| e.to_string()),
            )
        });
    }
    pub fn open_dialog(&self) {
        self.spawn("file-dialog", || {
            Message::OpenPaths(
                rfd::FileDialog::new()
                    .set_title("Open in FED")
                    .pick_files()
                    .unwrap_or_default(),
            )
        });
    }
    pub fn folder_dialog(&self) {
        self.spawn("folder-dialog", || {
            Message::Folder(
                rfd::FileDialog::new()
                    .set_title("Open workspace folder")
                    .pick_folder(),
            )
        });
    }
    pub fn save_dialog(&self, id: u64, name: String, folder: Option<PathBuf>) {
        self.spawn("save-dialog", move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Save file — FED")
                .set_file_name(name);
            if let Some(folder) = folder {
                dialog = dialog.set_directory(folder);
            }
            let path = dialog.save_file().map(|path| {
                path.canonicalize().unwrap_or_else(|_| {
                    path.parent()
                        .and_then(|p| p.canonicalize().ok())
                        .unwrap_or_default()
                        .join(path.file_name().unwrap_or_default())
                })
            });
            Message::SaveTarget { id, path }
        });
    }
    pub fn terminal(&self, path: PathBuf) {
        let ctx = self.ctx.clone();
        self.spawn("terminal-start", move || {
            Message::Terminal(
                Terminal::spawn(&path, Arc::new(move || ctx.request_repaint()))
                    .map_err(|e| format!("{e:#}")),
            )
        });
    }
    pub fn git(&self, path: PathBuf) {
        self.spawn("git", move || {
            let run = |args: &[&str]| {
                let mut command = Command::new("git");
                command.args(args).current_dir(&path);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x08000000);
                }
                command
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            };
            Message::Git {
                branch: run(&["branch", "--show-current"]).unwrap_or_default(),
                status: run(&["status", "--short"]).unwrap_or_else(|| {
                    "This folder is not a Git repository, or Git is not on PATH.".into()
                }),
            }
        });
    }
    pub fn search(&self, root: PathBuf, query: String, generation: u64) {
        self.spawn("search", move || {
            let mut results = Vec::new();
            if !query.is_empty() {
                for entry in ignore::WalkBuilder::new(root)
                    .hidden(false)
                    .build()
                    .filter_map(Result::ok)
                {
                    if !entry.file_type().is_some_and(|t| t.is_file())
                        || entry.path().components().any(|c| c.as_os_str() == ".git")
                    {
                        continue;
                    }
                    if entry
                        .metadata()
                        .map(|m| m.len() > 2 * 1024 * 1024)
                        .unwrap_or(true)
                    {
                        continue;
                    }
                    let Ok(text) = std::fs::read_to_string(entry.path()) else {
                        continue;
                    };
                    if text.contains('\0') {
                        continue;
                    }
                    for (line, text) in text.lines().enumerate() {
                        if text.contains(&query) {
                            results.push(SearchResult {
                                path: entry.path().to_owned(),
                                line,
                                preview: text.trim().chars().take(180).collect(),
                            });
                            if results.len() >= 1000 {
                                break;
                            }
                        }
                    }
                    if results.len() >= 1000 {
                        break;
                    }
                }
            }
            Message::Search {
                generation,
                results,
            }
        });
    }
}
