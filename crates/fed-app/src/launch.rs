use std::{ffi::OsString, path::PathBuf};

#[derive(Default)]
pub struct LaunchOptions {
    pub paths: Vec<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub demo: Option<usize>,
}

impl LaunchOptions {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        let mut positional = false;
        while let Some(arg) = args.next() {
            if !positional && arg == "--" {
                positional = true;
            } else if !positional && arg == "--demo" {
                options.demo = Some(3);
            } else if !positional
                && let Some(step) = arg.to_str().and_then(|s| s.strip_prefix("--demo="))
            {
                options.demo = Some(
                    step.parse::<usize>()
                        .ok()
                        .filter(|n| (1..=6).contains(n))
                        .ok_or(
                            "Use --demo=1 through --demo=6 to select how many edits to rewind",
                        )?,
                );
            } else if !positional && arg == "--screenshot" {
                options.screenshot = Some(
                    args.next()
                        .filter(|path| !path.is_empty())
                        .map(PathBuf::from)
                        .ok_or("--screenshot requires a PNG output path")?,
                );
            } else {
                options.paths.push(PathBuf::from(arg));
            }
        }
        if options.demo.is_some() && !options.paths.is_empty() {
            return Err("--demo opens a scratch tab and cannot take file paths".into());
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_is_isolated_from_files() {
        assert!(LaunchOptions::parse(["--demo", "file"].map(OsString::from)).is_err());
        assert_eq!(
            LaunchOptions::parse(["--demo"].map(OsString::from))
                .unwrap()
                .demo,
            Some(3)
        );
        assert!(LaunchOptions::parse(["--demo=0"].map(OsString::from)).is_err());
        assert!(
            LaunchOptions::parse(["--", "--demo"].map(OsString::from))
                .unwrap()
                .demo
                .is_none()
        );
    }

    #[test]
    fn capture_argument_is_not_opened_as_a_document() {
        let options = LaunchOptions::parse(
            ["workspace", "--screenshot", "capture.png", "src/main.rs"].map(OsString::from),
        )
        .unwrap();
        assert_eq!(options.screenshot, Some(PathBuf::from("capture.png")));
        assert_eq!(
            options.paths,
            [PathBuf::from("workspace"), PathBuf::from("src/main.rs")]
        );
        assert!(LaunchOptions::parse([OsString::from("--screenshot")]).is_err());
        assert_eq!(
            LaunchOptions::parse([OsString::from("--"), OsString::from("--screenshot")])
                .unwrap()
                .paths,
            [PathBuf::from("--screenshot")]
        );
    }
}
