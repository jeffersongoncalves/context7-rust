//! Terminal output shaped like Laravel's console components (info/warn/error
//! lines, two-column details, bullet lists, tasks) and Symfony's table, so
//! `context7` prints what the PHP version printed. Colours only on a terminal, and never with NO_COLOR
//! (`--ansi` / `--no-ansi` force them on/off).

use std::io::IsTerminal;

pub struct Out {
    color: bool,
    width: usize,
}

const RESET: &str = "\x1b[0m";

impl Out {
    pub fn new(force_color: Option<bool>) -> Self {
        let color = match force_color {
            Some(forced) => {
                if forced {
                    enable_ansi();
                }
                forced
            }
            None => {
                std::io::stdout().is_terminal()
                    && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
                    && enable_ansi()
            }
        };
        let width = std::env::var("COLUMNS")
            .ok()
            .and_then(|c| c.parse().ok())
            .or_else(|| terminal_size::terminal_size().map(|(w, _)| w.0 as usize))
            .unwrap_or(80);
        Self { color, width }
    }

    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}{RESET}")
        } else {
            s.to_string()
        }
    }

    /// Render `<comment>` (yellow) and `<fg=green|red>` highlights.
    fn markup(&self, s: &str) -> String {
        [
            ("<comment>", "\x1b[33m"),
            ("</comment>", RESET),
            ("<fg=green>", "\x1b[32m"),
            ("<fg=red>", "\x1b[31m"),
            ("</>", RESET),
        ]
        .iter()
        .fold(s.to_string(), |s, (tag, code)| {
            s.replace(tag, if self.color { code } else { "" })
        })
    }

    fn line(&self, label: &str, code: &str, message: &str) {
        println!("{}", self.format_line(label, code, message));
    }

    fn format_line(&self, label: &str, code: &str, message: &str) -> String {
        let mut message = message.to_string();
        if !message.ends_with(['.', '?', '!', ':']) {
            message.push('.');
        }
        format!(
            "\n  {} {}\n",
            self.paint(code, &format!(" {label} ")),
            self.markup(&message)
        )
    }

    pub fn info(&self, message: &str) {
        self.line("INFO", "44;37", message);
    }

    pub fn warn(&self, message: &str) {
        self.line("WARN", "43;30", message);
    }

    pub fn error(&self, message: &str) {
        self.line("ERROR", "41;37", message);
    }

    pub fn two_column(&self, first: &str, second: &str) {
        println!("{}", self.two_column_line(first, second));
    }

    /// Laravel drops trailing punctuation from the first column and leaves
    /// out the second column when it is empty.
    fn two_column_line(&self, first: &str, second: &str) -> String {
        let first = first.strip_suffix(['.', '?', '!', ':']).unwrap_or(first);
        let room = self.width.min(150).saturating_sub(4);
        let second_len = len(&self.plain(second));
        if second_len == 0 {
            let dots = room.saturating_sub(len(first) + 1);
            return format!("  {first} {}", self.paint("90", &".".repeat(dots.max(1))));
        }
        let dots = room.saturating_sub(len(first) + second_len + 2);
        format!(
            "  {first} {} {}",
            self.paint("90", &".".repeat(dots.max(1))),
            self.markup(second)
        )
    }

    /// Text without its markup tags, for width calculations.
    fn plain(&self, s: &str) -> String {
        Out {
            color: false,
            width: self.width,
        }
        .markup(s)
    }

    /// `  ⇂ item` per element, in gray.
    pub fn bullet_list(&self, items: &[String]) {
        for item in items {
            let item = item.strip_suffix(['.', '?', '!', ':']).unwrap_or(item);
            println!("{}", self.paint("90", &format!("  ⇂ {item}")));
        }
    }

    /// Run a step, then print `  description ...... 12ms DONE` (or FAIL).
    pub fn task<T, E>(&self, description: &str, f: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let start = std::time::Instant::now();
        let result = f();
        let ms = start.elapsed().as_millis();
        let status = if result.is_ok() {
            self.paint("1;32", "DONE")
        } else {
            self.paint("1;31", "FAIL")
        };
        let time = format!("{ms}ms");
        let room = self.width.min(150).saturating_sub(4);
        let dots = room.saturating_sub(len(description) + time.len() + 4 + 3);
        println!(
            "  {description} {} {} {status}",
            self.paint("90", &".".repeat(dots.max(1))),
            self.paint("90", &time)
        );
        result
    }

    /// Symfony console table, default style. A cell with line breaks spans
    /// several lines of its row, like Symfony.
    pub fn table(&self, headers: &[&str], rows: &[Vec<String>]) {
        let rows: Vec<Vec<String>> = rows
            .iter()
            .flat_map(|r| {
                let cells: Vec<Vec<&str>> = r.iter().map(|c| c.split('\n').collect()).collect();
                let height = cells.iter().map(Vec::len).max().unwrap_or(1);
                (0..height)
                    .map(|i| {
                        cells
                            .iter()
                            .map(|c| c.get(i).unwrap_or(&"").trim_end_matches('\r').to_string())
                            .collect()
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let rows = &rows;
        let widths: Vec<usize> = (0..headers.len())
            .map(|i| {
                rows.iter()
                    .map(|r| len(&r[i]))
                    .chain([len(headers[i])])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let border = widths.iter().fold("+".to_string(), |acc, w| {
            format!("{acc}{}+", "-".repeat(w + 2))
        });
        let row = |cells: Vec<String>, header: bool| {
            cells
                .iter()
                .zip(&widths)
                .fold("|".to_string(), |acc, (cell, w)| {
                    let padded = format!("{cell}{}", " ".repeat(w - len(cell)));
                    let padded = if header {
                        self.paint("32", &padded)
                    } else {
                        padded
                    };
                    format!("{acc} {padded} |")
                })
        };
        println!("{border}");
        println!(
            "{}",
            row(headers.iter().map(|h| h.to_string()).collect(), true)
        );
        println!("{border}");
        for r in rows {
            println!("{}", row(r.clone(), false));
        }
        println!("{border}");
    }
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// Colours need virtual-terminal processing on the Windows console.
#[cfg(windows)]
fn enable_ansi() -> bool {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: plain console API calls on this process's own stdout handle.
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        GetConsoleMode(handle, &mut mode) != 0
            && SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
fn enable_ansi() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_column_fills_the_width_with_dots() {
        let out = Out {
            color: false,
            width: 40,
        };
        let line = out.two_column_line("Package", "vendor/pkg");
        assert_eq!(line, format!("  Package {} vendor/pkg", ".".repeat(17)));
        assert_eq!(line.len(), 38);
    }
}
