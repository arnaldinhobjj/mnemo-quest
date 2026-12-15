//! System notifications, through the operating system's own command line tool so no extra
//! libraries are needed: `osascript` (AppleScript `display notification`) on macOS,
//! `notify-send` on Linux. Elsewhere, or when the tool is missing, nothing is shown.

use std::io;
use std::process::{Command, Stdio};

/// The program and arguments that show a notification on this system, if there is one.
pub fn command(title: &str, body: &str) -> Option<(String, Vec<String>)> {
    command_for(std::env::consts::OS, title, body)
}

/// [`command`] for a given `std::env::consts::OS` value (separate so each system's form can
/// be tested anywhere).
pub fn command_for(os: &str, title: &str, body: &str) -> Option<(String, Vec<String>)> {
    match os {
        "macos" => Some((
            "osascript".into(),
            vec![
                "-e".into(),
                format!(
                    "display notification {} with title {}",
                    applescript_string(body),
                    applescript_string(title)
                ),
            ],
        )),
        "linux" | "freebsd" | "openbsd" | "netbsd" => Some((
            "notify-send".into(),
            vec![
                "--app-name=Mnemo".into(),
                "--".into(),
                title.into(),
                body.into(),
            ],
        )),
        _ => None,
    }
}

/// `s` as an AppleScript string literal: quoted, with backslashes and quotes escaped and
/// line breaks turned into spaces.
fn applescript_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Shows a notification without waiting for it (the tool runs in the background and is
/// reaped on a helper thread). Errors only when the tool can't be started.
pub fn send(title: &str, body: &str) -> io::Result<()> {
    let Some((program, args)) = command(title, body) else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "notifications aren't supported on this system",
        ));
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_each_systems_command() {
        let (p, a) = command_for("macos", "Time \"now\"", "3 due\\ok\nnext").unwrap();
        assert_eq!(p, "osascript");
        assert_eq!(
            a,
            [
                "-e",
                r#"display notification "3 due\\ok next" with title "Time \"now\"""#
            ]
        );
        let (p, a) = command_for("linux", "-t", "b").unwrap();
        assert_eq!(p, "notify-send");
        assert_eq!(
            a,
            ["--app-name=Mnemo", "--", "-t", "b"],
            "titles can't be read as flags"
        );
        assert!(command_for("windows", "t", "b").is_none());
    }
}
