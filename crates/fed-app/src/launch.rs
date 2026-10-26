use std::{ffi::OsString, path::PathBuf};

#[derive(Default)]
pub struct LaunchOptions {
    pub paths: Vec<PathBuf>,
    pub screenshot: Option<PathBuf>,
}

impl LaunchOptions {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        let mut positional = false;
        while let Some(arg) = args.next() {
            if !positional && arg == "--" {
                positional = true;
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
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
