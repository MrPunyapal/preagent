//! The workspace view owns layout and scrolling, never launch decisions.
use super::{agent, Workspace};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use std::{
    env,
    io::{self, Write},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const SURFACE: Color = rgb(13, 17, 23);
const TEXT: Color = rgb(230, 237, 243);
const MUTED: Color = rgb(156, 170, 185);
const RULE: Color = rgb(127, 148, 171);
const BLUE: Color = rgb(88, 166, 255);
const GREEN: Color = rgb(86, 211, 144);
const GOLD: Color = rgb(227, 179, 65);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb { r, g, b }
}

// Only sanitize the displayed copy. Preserve whitespace and cluster boundaries.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    layout(text, width, None).0
}

fn layout(text: &str, width: usize, cursor: Option<usize>) -> (Vec<String>, (usize, usize)) {
    let mut lines = vec![String::new()];
    let mut caret = (0, 0);
    let mut used = 0;
    for (index, cluster) in text.grapheme_indices(true) {
        if Some(index) == cursor {
            caret = (lines.len() - 1, used);
        }
        let s = match cluster {
            "\n" | "\r\n" => {
                lines.push(String::new());
                used = 0;
                continue;
            }
            "\t" => " ",
            s if s.chars().any(char::is_control) => "�",
            s => s,
        };
        let n = s.width();
        if used + n > width {
            lines.push(String::new());
            used = 0;
            if Some(index) == cursor {
                caret = (lines.len() - 1, 0);
            }
        }
        lines.last_mut().unwrap().push_str(s);
        used += n;
    }
    if cursor == Some(text.len()) {
        if used == width {
            lines.push(String::new());
            used = 0;
        }
        caret = (lines.len() - 1, used);
    }
    (lines, caret)
}

type Lines = Vec<(Color, String)>;

fn prose(lines: &mut Lines, color: Color, text: &str, width: usize) {
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.width() + 1 + word.width() > width {
                lines.push((color, std::mem::take(&mut line)));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.extend(wrap(&line, width).into_iter().map(|s| (color, s)));
    }
}

fn details(app: &Workspace, width: usize) -> Lines {
    let mut lines = vec![];
    if !app.confirming {
        let Some(d) = &app.decision else {
            for (heading, body) in [
                (
                    "01  Describe the task",
                    "Include the outcome, constraints and a way to verify the change.",
                ),
                (
                    "02  Analyze locally",
                    "Enter shows the suggested effort and reviews your prompt without sending it.",
                ),
                (
                    "03  Review before launch",
                    "F5 shows the exact arguments. Only F6 in review starts the agent.",
                ),
            ] {
                if !lines.is_empty() {
                    lines.push((TEXT, String::new()));
                }
                lines.push((BLUE, heading.into()));
                prose(&mut lines, TEXT, body, width);
            }
            return lines;
        };
        prose(
            &mut lines,
            if d.uncertain { GOLD } else { GREEN },
            &format!(
                "{}  /  {}  /  {} effort ({})",
                d.intent.as_str(),
                d.tier.as_str(),
                d.tier.suggested_effort(),
                d.tier_label()
            ),
            width,
        );
        prose(&mut lines, MUTED, &d.reasons.join(" · "), width);
        prose(&mut lines, GOLD, &d.review_guidance(), width);
        lines.push((TEXT, String::new()));
        lines.push((BLUE, "Prompt review · original unchanged".into()));
        for item in crate::prompt_review::suggestions(d) {
            let start = lines.len();
            prose(&mut lines, TEXT, item, width - 2);
            for (i, (_, line)) in lines[start..].iter_mut().enumerate() {
                line.insert_str(0, if i == 0 { "• " } else { "  " });
            }
        }
        lines.push((TEXT, String::new()));
        lines.push((BLUE, "Launch preview · no agent started".into()));
    }
    let args = agent::invocation(&app.options).display();
    // Prefer spaces when wrapping arguments, retaining every original byte.
    let mut line = String::new();
    for part in args.split_inclusive(' ') {
        if !line.is_empty() && line.width() + part.width() > width {
            lines.push((TEXT, std::mem::take(&mut line)));
        }
        if part.width() > width {
            let mut chunk = wrap(part, width);
            line = chunk.pop().unwrap();
            lines.extend(chunk.into_iter().map(|s| (TEXT, s)));
        } else {
            line.push_str(part);
        }
    }
    lines.push((TEXT, line));
    lines
}

struct Canvas<W> {
    out: W,
    width: usize,
    color: bool,
}

impl<W: Write> Canvas<W> {
    fn put(&mut self, x: usize, y: usize, color: Color, text: &str) -> io::Result<()> {
        debug_assert!(x + text.width() <= self.width + 1);
        queue!(self.out, MoveTo(x as u16, y as u16))?;
        if self.color {
            queue!(self.out, SetForegroundColor(color))?;
        }
        queue!(self.out, Print(text))
    }

    fn panel(&mut self, y: usize, h: usize, title: &str, color: Color) -> io::Result<()> {
        let top = format!("╭─ {title} {}╮", "─".repeat(self.width - title.width() - 5));
        self.put(1, y, color, &top)?;
        for r in y + 1..=y + h {
            self.put(1, r, color, "│")?;
            self.put(self.width, r, color, "│")?;
        }
        self.put(
            1,
            y + h + 1,
            color,
            &format!("╰{}╯", "─".repeat(self.width - 2)),
        )
    }

    fn shortcuts(&mut self, y: usize, items: &[(&str, &str)]) -> io::Result<()> {
        let mut x = 2;
        for (i, &(key, label)) in items.iter().enumerate() {
            if self.width >= 52 {
                x = 2 + i * (self.width / 3).min(24);
            }
            self.put(x, y, BLUE, key)?;
            x += key.len() + 1;
            self.put(x, y, TEXT, label)?;
            x += label.len() + 2;
        }
        Ok(())
    }
}

pub(super) fn draw(out: &mut impl Write, app: &mut Workspace) -> io::Result<bool> {
    let (cols, rows) = terminal::size()?;
    let color = env::var_os("NO_COLOR").map_or(true, |v| v.is_empty());
    let visible = render(out, app, cols.into(), rows.into(), color)?;
    out.flush()?;
    Ok(visible)
}

fn render(
    out: &mut impl Write,
    app: &mut Workspace,
    cols: usize,
    rows: usize,
    color: bool,
) -> io::Result<bool> {
    queue!(out, Hide, ResetColor, MoveTo(0, 0))?;
    if color {
        queue!(out, SetBackgroundColor(SURFACE))?;
    }
    queue!(out, Clear(ClearType::All))?;
    if cols < 44 || rows < 16 {
        let msg = "Resize to 44 x 16. Ctrl+C quits.";
        if rows > 0 {
            queue!(out, Print(&msg[..msg.len().min(cols.saturating_sub(1))]))?;
        }
        return Ok(false);
    }
    let mut c = Canvas {
        out,
        width: cols - 2,
        color,
    };
    let width = cols - 6;
    let roomy = rows >= 26;
    let gap = usize::from(roomy);
    let status = if app.confirming {
        "Launch review"
    } else if app.decision.is_some() {
        "Analyzed locally"
    } else {
        "Local analysis"
    };
    c.put(2, gap, BLUE, "PREAGENT")?;
    c.put(12, gap, MUTED, concat!("v", env!("CARGO_PKG_VERSION")))?;
    c.put(
        cols - 2 - status.len(),
        gap,
        if app.confirming { GOLD } else { GREEN },
        status,
    )?;
    let effort = app.options.effort.as_deref().unwrap_or("agent default");
    let settings = format!("{}  ·  Effort: {effort}", app.options.agent.as_str());
    c.put(2, gap + 1, MUTED, &settings)?;
    let mut y = 2 + gap * 2;
    let mut caret = None;
    let mut notices = vec![];
    let (label, border, keys) = if app.confirming {
        c.put(2, y, GOLD, "Agent provider may use a paid service.")?;
        y += 1 + gap;
        ("Agent arguments", GOLD, 1)
    } else {
        prose(&mut notices, GOLD, app.notice, width);
        let prompt = &app.options.prompt;
        let (editor, (row, col)) = layout(prompt, width, Some(app.cursor));
        let h = editor
            .len()
            .clamp(if roomy { 3 } else { 1 }, (rows / 5).min(8));
        let start = (row + 1).saturating_sub(h);
        c.panel(y, h, "Task", BLUE)?;
        for (i, s) in editor.iter().skip(start).take(h).enumerate() {
            c.put(3, y + 1 + i, TEXT, s)?;
        }
        if prompt.is_empty() {
            c.put(4, y + 1, MUTED, "What should the agent do?")?;
        }
        caret = Some((3 + col.min(width - 1), y + 1 + row - start));
        y += h + 2 + gap;
        if app.decision.is_some() {
            ("Routing", RULE, 3)
        } else {
            ("Getting started", RULE, 3)
        }
    };
    let lines = details(app, width);
    let available = rows - y - 2 - keys - notices.len();
    let h = available.saturating_sub(gap).max(1).min(lines.len());
    app.preview_page = h;
    app.preview_offset = app.preview_offset.min(lines.len() - h);
    let title = if h < lines.len() {
        format!("{label} · {}/{}", app.preview_offset + h, lines.len())
    } else {
        label.into()
    };
    c.panel(y, h, &title, border)?;
    for (i, (color, s)) in lines.iter().skip(app.preview_offset).take(h).enumerate() {
        c.put(3, y + i + 1, *color, s)?;
    }
    y += h + 2 + gap;
    for (color, s) in notices {
        c.put(2, y, color, &s)?;
        y += 1;
    }
    if app.confirming {
        c.shortcuts(
            y,
            &[("F6", "Launch"), ("Esc", "Back"), ("PgUp/Dn", "Scroll")],
        )?;
    } else {
        c.shortcuts(
            y,
            &[("Enter", "Analyze"), ("F5", "Review"), ("Esc", "Quit")],
        )?;
        c.shortcuts(
            y + 1,
            &[("F3", "Newline"), ("F4", "Editor"), ("PgUp/Dn", "Scroll")],
        )?;
        c.shortcuts(y + 2, &[("Tab", "Agent"), ("F2", "Effort")])?;
    }
    if let Some((x, y)) = caret {
        queue!(c.out, MoveTo(x as u16, y as u16), Show)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(app: &mut Workspace, code: KeyCode) {
        app.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn grapheme_movement_deletion_and_wrapping() {
        let mut app = Workspace::new(true);
        app.insert("e\u{301}👩‍💻\r\n中");
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.options.prompt, "e\u{301}\r\n中");
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Delete);
        assert_eq!(app.options.prompt, "\r\n中");
        assert_eq!(layout("abc👩‍💻", 4, Some(3)).1, (1, 0));
        assert_eq!(layout("中", 2, Some(3)).1, (1, 0));
    }

    #[test]
    fn resize_and_no_color_preserve_the_prompt() {
        let mut app = Workspace::new(true);
        let prompt = "Test 中\x1b[31m".repeat(60);
        app.insert(&prompt);
        for (cols, rows) in [
            (0, 0),
            (2, 1),
            (43, 16),
            (44, 15),
            (44, 16),
            (60, 20),
            (80, 24),
            (96, 32),
        ] {
            let mut frame = vec![];
            let visible = render(&mut frame, &mut app, cols, rows, false).unwrap();
            assert_eq!(visible, cols >= 44 && rows >= 16);
            let s = String::from_utf8(frame).unwrap();
            assert!(!s.contains("[38;") && !s.contains("[48;") && !s.contains("\x1b[31m"));
            assert_eq!(s.contains("Analyze"), visible);
            assert_eq!(app.options.prompt, prompt);
        }
    }

    #[test]
    fn scroll_review_without_changing_invocation() {
        let mut app = Workspace::new(true);
        app.insert(&"Fix duplicate webhook payments. ".repeat(40));
        press(&mut app, KeyCode::Enter);
        let args = agent::invocation(&app.options).display();
        assert!(app.options.effort.is_none());
        press(&mut app, KeyCode::F(5));
        assert_eq!(
            details(&app, 38)
                .into_iter()
                .map(|(_, s)| s)
                .collect::<String>(),
            args
        );
        for _ in 0..6 {
            let mut frame = vec![];
            render(&mut frame, &mut app, 44, 16, true).unwrap();
            let s = String::from_utf8(frame).unwrap();
            assert!(s.contains("paid service") && s.contains("F6"));
            press(&mut app, KeyCode::PageDown);
        }
        assert!(app.preview_offset > 0);
        assert_eq!(agent::invocation(&app.options).display(), args);
    }
}
