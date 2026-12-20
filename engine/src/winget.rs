//! Winget as the package manager: `winget export` to see what is installed,
//! `winget install` to install, `winget upgrade` to list and install updates.
//! Only the community source is used.

use std::collections::HashSet;
use std::io::{BufReader, Read};
use std::os::windows::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::apps::{parse_export, parse_upgrades, PackageManager, Upgrade};
use crate::Error;

/// Keeps a console window from flashing up behind the interface.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `winget install` on a program that is installed and up to date.
const UPDATE_NOT_APPLICABLE: u32 = 0x8A15_002B;
/// `winget upgrade --all` when some of the programs could not be updated.
const UPDATE_ALL_HAS_FAILURE: u32 = 0x8A15_002C;
/// `winget upgrade` when it found nothing to list.
const NO_APPLICATIONS_FOUND: u32 = 0x8A15_0014;
const SOURCE: &str = "winget";

#[derive(Debug, Clone, Copy, Default)]
pub struct Winget;

fn run(args: &[&str]) -> Result<Output, Error> {
    Command::new("winget")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| Error::Winget(format!("could not start winget: {error}")))
}

/// The last line winget printed that reads as a sentence. Its progress bars
/// are drawn with carriage returns and block characters, which are skipped.
fn last_message(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout);
    text.split(['\n', '\r'])
        .map(str::trim)
        .rfind(|line| is_sentence(line))
        .unwrap_or_default()
        .to_string()
}

/// Whether a line of winget's output reads as a sentence, not as a progress bar.
fn is_sentence(line: &str) -> bool {
    line.chars().filter(|c| c.is_alphabetic()).count() >= 4
}

impl Winget {
    /// Installs one package from the given winget source.
    fn install_from(id: &str, source: &str) -> Result<(), Error> {
        let output = run(&[
            "install",
            "--id",
            id,
            "--exact",
            "--source",
            source,
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])?;
        let code = output.status.code().unwrap_or(-1) as u32;
        if output.status.success() || code == UPDATE_NOT_APPLICABLE {
            Ok(())
        } else {
            Err(failure(&output))
        }
    }

    /// Installs an app from the Microsoft Store by its Store id.
    pub fn install_from_store(&mut self, id: &str) -> Result<(), Error> {
        Self::install_from(id, "msstore")
    }

    /// Updates App Installer, the package winget itself ships in, from the
    /// community source. A new Windows ships a winget (1.6) that cannot reach
    /// the Microsoft Store source; a current one can.
    pub fn update_app_installer(&mut self) -> Result<(), Error> {
        let output = run(&[
            "upgrade",
            "--id",
            "Microsoft.AppInstaller",
            "--exact",
            "--source",
            SOURCE,
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])?;
        let code = output.status.code().unwrap_or(-1) as u32;
        if output.status.success() || code == UPDATE_NOT_APPLICABLE || code == NO_APPLICATIONS_FOUND {
            Ok(())
        } else {
            Err(failure(&output))
        }
    }

    /// The programs winget can update. Reads only: nothing is installed.
    pub fn upgrades(&self) -> Result<Vec<Upgrade>, Error> {
        let output = run(&["upgrade", "--source", SOURCE, "--disable-interactivity"])?;
        let found = parse_upgrades(&String::from_utf8_lossy(&output.stdout), SOURCE);
        let code = output.status.code().unwrap_or(-1) as u32;
        if found.is_empty() && !output.status.success() && code != UPDATE_NOT_APPLICABLE && code != NO_APPLICATIONS_FOUND {
            return Err(failure(&output));
        }
        Ok(found)
    }

    /// Updates every program winget has a newer version of, passing on each
    /// sentence winget prints as it goes. Returns its last one.
    pub fn upgrade_all(&mut self, mut on_line: impl FnMut(&str)) -> Result<String, Error> {
        let mut child = Command::new("winget")
            .args([
                "upgrade",
                "--all",
                "--source",
                SOURCE,
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| Error::Winget(format!("could not start winget: {error}")))?;
        let mut last = String::new();
        if let Some(stdout) = child.stdout.take() {
            let mut piece: Vec<u8> = Vec::new();
            let mut flush = |piece: &mut Vec<u8>| {
                let text = String::from_utf8_lossy(piece);
                let line = text.trim();
                if is_sentence(line) {
                    on_line(line);
                    last = line.to_string();
                }
                piece.clear();
            };
            // Progress bars end in a carriage return, sentences in a line feed.
            for byte in BufReader::new(stdout).bytes().map_while(Result::ok) {
                if byte == b'\n' || byte == b'\r' {
                    flush(&mut piece);
                } else {
                    piece.push(byte);
                }
            }
            flush(&mut piece);
        }
        let status = child.wait().map_err(|error| Error::Winget(error.to_string()))?;
        let code = status.code().unwrap_or(-1) as u32;
        if status.success() || code == UPDATE_NOT_APPLICABLE {
            Ok(last)
        } else if code == UPDATE_ALL_HAS_FAILURE {
            Err(Error::Winget(if last.is_empty() { "some programs were not updated".to_string() } else { last }))
        } else {
            Err(Error::Winget(if last.is_empty() { format!("exit code 0x{code:08X}") } else { format!("{last} (0x{code:08X})") }))
        }
    }
}

fn failure(output: &Output) -> Error {
    // An exit code is an HRESULT, printed the way winget's documentation lists them.
    let code = output.status.code().unwrap_or(-1) as u32;
    let message = last_message(output);
    Error::Winget(if message.is_empty() { format!("exit code 0x{code:08X}") } else { format!("{message} (0x{code:08X})") })
}

impl PackageManager for Winget {
    fn installed(&self) -> Result<HashSet<String>, Error> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = std::env::temp_dir().join(format!("chysto-winget-{}-{stamp}.json", std::process::id()));
        let file = path.to_string_lossy().into_owned();
        let output = run(&["export", "--output", &file, "--source", "winget", "--disable-interactivity"]);
        let text = std::fs::read_to_string(&path);
        let _ = std::fs::remove_file(&path);
        let output = output?;
        if !output.status.success() {
            return Err(failure(&output));
        }
        parse_export(&text?)
    }

    fn install(&mut self, id: &str) -> Result<(), Error> {
        Self::install_from(id, SOURCE)
    }
}
