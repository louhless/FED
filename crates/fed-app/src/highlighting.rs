use fed_language::{
    Language,
    syntax::{Syntax, Token},
};
use ropey::Rope;
use std::{ops::Range, sync::mpsc};

pub struct Request {
    pub revision: u64,
    pub text: Rope,
    pub range: Range<usize>,
}
pub struct Highlight {
    pub revision: u64,
    pub range: Range<usize>,
    pub spans: Vec<(Range<usize>, Token)>,
    pub error: Option<String>,
}
pub struct Service {
    pub requests: mpsc::SyncSender<Request>,
    pub results: mpsc::Receiver<Highlight>,
}

impl Service {
    pub fn new(language: Language, ctx: egui::Context) -> Self {
        let (requests, rx) = mpsc::sync_channel::<Request>(1);
        let (tx, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("fed-syntax".into())
            .spawn(move || {
                let mut syntax = Syntax::new(language);
                let mut last_revision = None;
                for request in rx {
                    let mut error = None;
                    let spans = match &mut syntax {
                        Ok(Some(syntax)) => {
                            if last_revision != Some(request.revision) {
                                syntax.update(request.text);
                                last_revision = Some(request.revision);
                            }
                            syntax.spans(request.range.clone())
                        }
                        Ok(None) => Vec::new(),
                        Err(e) => {
                            error = Some(e.to_string());
                            Vec::new()
                        }
                    };
                    if tx
                        .send(Highlight {
                            revision: request.revision,
                            range: request.range,
                            spans,
                            error,
                        })
                        .is_err()
                    {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("Cannot start syntax worker");
        Self { requests, results }
    }
}
