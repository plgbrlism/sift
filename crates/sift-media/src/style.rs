use anstream::AutoStream;
use anstyle::{AnsiColor, Color, Style};
use std::fmt;
use std::io::{IsTerminal, Write};
use std::sync::OnceLock;

use sift_media_core::error::ErrorRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

static MODE: OnceLock<ColorMode> = OnceLock::new();

pub const ERROR: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Red)));
pub const ACCENT: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Cyan)));
pub const DIM: Style = Style::new().dimmed();

pub fn init(mode: ColorMode, json: bool) {
    let selected = if json { ColorMode::Never } else { mode };
    let _ = MODE.set(selected);
}

pub fn mode_from_args(raw_args: &[String]) -> ColorMode {
    let mut mode = ColorMode::Auto;
    let mut iter = raw_args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--" {
            break;
        }
        if arg == "--color" {
            if let Some(value) = iter.next() {
                mode = parse_mode(value).unwrap_or(mode);
            }
        } else if let Some(value) = arg.strip_prefix("--color=") {
            mode = parse_mode(value).unwrap_or(mode);
        }
    }
    mode
}

fn parse_mode(value: &str) -> Option<ColorMode> {
    match value {
        "auto" => Some(ColorMode::Auto),
        "always" => Some(ColorMode::Always),
        "never" => Some(ColorMode::Never),
        _ => None,
    }
}

fn active_mode() -> ColorMode {
    *MODE.get().unwrap_or(&ColorMode::Auto)
}

fn choice(is_terminal: bool) -> anstream::ColorChoice {
    match active_mode() {
        ColorMode::Never => anstream::ColorChoice::Never,
        ColorMode::Always => anstream::ColorChoice::Always,
        ColorMode::Auto => {
            let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
            let dumb_term = std::env::var_os("TERM").is_some_and(|v| v == "dumb");
            if is_terminal && !no_color && !dumb_term {
                anstream::ColorChoice::Always
            } else {
                anstream::ColorChoice::Never
            }
        }
    }
}

fn stderr() -> AutoStream<std::io::Stderr> {
    let raw = std::io::stderr();
    let choice = choice(raw.is_terminal());
    AutoStream::new(raw, choice)
}

pub fn errln(args: fmt::Arguments<'_>) {
    let mut err = stderr();
    let _ = err.write_fmt(args);
    let _ = err.write_all(b"\n");
    let _ = err.flush();
}

pub fn paint(style: Style, text: impl fmt::Display) -> String {
    format!("{style}{text}{style:#}")
}

pub fn error_record(error: &ErrorRecord) {
    if error.path.is_empty() {
        errln(format_args!(
            "{} [{}]: {}",
            paint(ERROR, "error"),
            paint(ACCENT, &error.stage),
            paint(ERROR, &error.error)
        ));
    } else {
        errln(format_args!(
            "{} [{}] {}: {}",
            paint(ERROR, "error"),
            paint(ACCENT, &error.stage),
            paint(DIM, &error.path),
            paint(ERROR, &error.error)
        ));
    }
    if !error.hint.is_empty() {
        errln(format_args!(
            "  {} {}",
            paint(ACCENT, "hint:"),
            paint(DIM, &error.hint)
        ));
    }
}
