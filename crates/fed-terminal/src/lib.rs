//! A real PTY connected to a VT100 screen with bounded scrollback.
use anyhow::{Context, Result};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
};
pub use vt100::Color;

enum Input {
    Data(Vec<u8>),
    Resize(u16, u16),
    Stop,
}

// cmd.exe treats a verbatim drive path as UNC and silently falls back to Windows.
// Keep filesystem paths canonical in the editor, but pass a conventional path to shells.
fn shell_directory(path: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
        let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
        if wide.starts_with(&unc) {
            let normal = [vec![92, 92], wide[unc.len()..].to_vec()].concat();
            return std::ffi::OsString::from_wide(&normal).into();
        }
        if wide.starts_with(&verbatim) {
            return std::ffi::OsString::from_wide(&wide[verbatim.len()..]).into();
        }
    }
    path.to_owned()
}

pub struct Terminal {
    input: mpsc::Sender<Input>,
    screen: Arc<Mutex<vt100::Parser<Replies>>>,
    pub errors: mpsc::Receiver<String>,
    size: (u16, u16),
}

struct Replies(mpsc::Sender<Input>);

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        _i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let parameter = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        let reply = match (c, parameter) {
            ('n', 6) => {
                let (row, col) = screen.cursor_position();
                format!("\x1b[{};{}R", row + 1, col + 1)
            }
            ('n', 5) => "\x1b[0n".into(),
            ('c', 0) => "\x1b[?1;2c".into(),
            _ => return,
        };
        let _ = self.0.send(Input::Data(reply.into_bytes()));
    }
}

impl Terminal {
    /// Call on a worker thread: opening ConPTY and launching a shell can block.
    pub fn spawn(cwd: &Path, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        let pair = native_pty_system().openpty(PtySize {
            rows: 24,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        #[cfg(windows)]
        let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
        #[cfg(not(windows))]
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let mut command = CommandBuilder::new(shell);
        command.cwd(shell_directory(cwd));
        command.env("TERM", "xterm-256color");
        let mut child = pair
            .slave
            .spawn_command(command)
            .context("Cannot launch terminal shell")?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        let (input, inputs) = mpsc::channel();
        let screen = Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(
            std::num::NonZeroU16::new(24).unwrap(),
            std::num::NonZeroU16::new(100).unwrap(),
            10_000,
            Replies(input.clone()),
        )));
        let read_screen = screen.clone();
        let (errors, error_rx) = mpsc::channel();
        let read_errors = errors.clone();
        let read_wake = wake.clone();
        thread::Builder::new()
            .name("fed-pty-reader".into())
            .spawn(move || {
                let mut bytes = [0; 8192];
                loop {
                    match reader.read(&mut bytes) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut parser) = read_screen.lock() {
                                parser.process(&bytes[..n]);
                            }
                            read_wake();
                        }
                        Err(error) => {
                            let _ = read_errors.send(format!("Terminal read: {error}"));
                            break;
                        }
                    }
                }
                let _ = read_errors.send("Shell exited".into());
                read_wake();
            })?;
        let resize_screen = screen.clone();
        thread::Builder::new()
            .name("fed-pty-input".into())
            .spawn(move || {
                let master: Box<dyn MasterPty + Send> = pair.master;
                for input in inputs {
                    let result: Result<()> = match input {
                        Input::Data(data) => writer
                            .write_all(&data)
                            .and_then(|_| writer.flush())
                            .map_err(Into::into),
                        Input::Resize(rows, cols) => {
                            if let Ok(mut parser) = resize_screen.lock() {
                                parser.set_size(
                                    std::num::NonZeroU16::new(rows).unwrap(),
                                    std::num::NonZeroU16::new(cols).unwrap(),
                                );
                            }
                            master.resize(PtySize {
                                rows,
                                cols,
                                pixel_width: 0,
                                pixel_height: 0,
                            })
                        }
                        Input::Stop => break,
                    };
                    if let Err(error) = result {
                        let _ = errors.send(error.to_string());
                        wake();
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            })?;
        Ok(Self {
            input,
            screen,
            errors: error_rx,
            size: (24, 100),
        })
    }
    pub fn write(&self, data: impl Into<Vec<u8>>) {
        let _ = self.input.send(Input::Data(data.into()));
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let size = (rows.clamp(2, 200), cols.clamp(10, 500));
        if self.size != size {
            self.size = size;
            let _ = self.input.send(Input::Resize(size.0, size.1));
        }
    }
    pub fn screen(&self) -> vt100::Screen {
        self.screen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .screen()
            .clone()
    }
    pub fn scroll(&self, delta: i32) {
        if let Ok(mut parser) = self.screen.lock() {
            let offset = (parser.screen().scrollback() as i32 + delta).max(0) as usize;
            parser.screen_mut().set_scrollback(offset);
        }
    }
    pub fn reset_scroll(&self) {
        if let Ok(mut parser) = self.screen.lock() {
            parser.screen_mut().set_scrollback(0);
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.input.send(Input::Stop);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn real_shell_roundtrip_and_resize() -> anyhow::Result<()> {
        use std::{
            sync::{Arc, mpsc},
            time::{Duration, Instant},
        };
        let (tx, rx) = mpsc::channel();
        let cwd = std::env::temp_dir().canonicalize()?;
        let mut terminal = super::Terminal::spawn(
            &cwd,
            Arc::new(move || {
                let _ = tx.send(());
            }),
        )?;
        terminal.resize(30, 110);
        terminal.write(b"echo FED_PTY_ROUNDTRIP_OK\r".to_vec());
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if terminal
                .screen()
                .contents()
                .lines()
                .any(|line| line.trim() == "FED_PTY_ROUNDTRIP_OK")
            {
                break;
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "Shell did not return the marker: {}",
                terminal.screen().contents()
            );
            let _ = rx.recv_timeout(Duration::from_millis(100));
        }
        let (rows, cols) = terminal.screen().size();
        assert_eq!((rows.get(), cols.get()), (30, 110));
        terminal.write(if cfg!(windows) {
            b"cd\r".to_vec()
        } else {
            b"pwd\r".to_vec()
        });
        let expected = super::shell_directory(&cwd).to_string_lossy().into_owned();
        loop {
            if terminal
                .screen()
                .contents()
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case(&expected))
            {
                break;
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "Shell opened in the wrong directory: {}",
                terminal.screen().contents()
            );
            let _ = rx.recv_timeout(Duration::from_millis(100));
        }
        Ok(())
    }
    #[test]
    fn vt_screen_interprets_cursor_and_colors() {
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            100,
        );
        parser.process(b"hello\r\n\x1b[31mred\x1b[0m\x1b[1;1HX");
        assert!(parser.screen().contents().starts_with("Xello\nred"));
        assert_eq!(
            parser.screen().cell(1, 0).unwrap().fgcolor(),
            vt100::Color::Idx(1)
        );
    }
}
