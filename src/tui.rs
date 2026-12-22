use crate::{agent, cli::Agent, cli::Options, context, router, MAX_PROMPT_BYTES};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env, fs,
    fs::OpenOptions,
    io::{self, IsTerminal, Stdout, Write},
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
use unicode_width::UnicodeWidthChar;

struct Screen {
    out: Stdout,
    restore_needed: bool,
}

impl Screen {
    fn open() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "an interactive terminal is required; use 'preagent route' for pipes",
            ));
        }
        terminal::enable_raw_mode()?;
        let mut screen = Self {
            out: io::stdout(),
            restore_needed: true,
        };
        execute!(screen.out, EnterAlternateScreen, EnableBracketedPaste, Hide)?;
        Ok(screen)
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.restore_needed {
            return Ok(());
        }
        // Evaluate every reset even if one command or flush fails.
        let steps = [
            execute!(self.out, ResetColor),
            execute!(self.out, DisableBracketedPaste),
            execute!(self.out, Show),
            execute!(self.out, LeaveAlternateScreen),
            terminal::disable_raw_mode(),
            self.out.flush(),
        ];
        for step in steps {
            step?;
        }
        self.restore_needed = false;
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

enum Next {
    Stay,
    Quit,
    Edit,
    Launch,
}

struct Workspace {
    options: Options,
    cursor: usize,
    decision: Option<router::Decision>,
    confirming: bool,
    preview_offset: usize,
    preview_page: usize,
    notice: &'static str,
}

impl Workspace {
    fn new(no_git: bool) -> Self {
        Self {
            options: Options {
                no_git,
                ..Options::default()
            },
            cursor: 0,
            decision: None,
            confirming: false,
            preview_offset: 0,
            preview_page: 1,
            notice: "",
        }
    }

    fn edited(&mut self) {
        self.decision = None;
        self.confirming = false;
        self.preview_offset = 0;
        self.notice = "";
    }

    fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.contains('\0') {
            self.notice = "NUL characters cannot be passed to a coding agent.";
        } else if self.options.prompt.len().saturating_add(text.len()) as u64 > MAX_PROMPT_BYTES {
            self.notice = "The task exceeds the 1 MiB limit.";
        } else {
            self.options.prompt.insert_str(self.cursor, text);
            self.cursor += text.len();
            self.edited();
        }
    }

    fn replace_prompt(&mut self, text: &str) {
        if text.contains('\0') {
            self.notice = "NUL characters cannot be passed to a coding agent.";
        } else if text.len() as u64 > MAX_PROMPT_BYTES {
            self.notice = "The task exceeds the 1 MiB limit.";
        } else {
            self.options.prompt.clear();
            self.options.prompt.push_str(text);
            self.cursor = text.len();
            self.edited();
        }
    }

    fn left(&self) -> usize {
        self.options.prompt[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn right(&self) -> usize {
        self.cursor
            + self.options.prompt[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        if key.kind == KeyEventKind::Release {
            return Next::Stay;
        }
        let pressed = key.kind == KeyEventKind::Press;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if ctrl && !alt && key.code == KeyCode::Char('c') {
            return Next::Quit;
        }
        if self.confirming {
            match key.code {
                KeyCode::F(6) if pressed && key.modifiers.is_empty() => return Next::Launch,
                KeyCode::Esc if pressed => self.confirming = false,
                KeyCode::PageUp => self.scroll(false),
                KeyCode::PageDown => self.scroll(true),
                _ => {}
            }
            return Next::Stay;
        }
        match key.code {
            KeyCode::Esc if pressed => return Next::Quit,
            KeyCode::Tab if pressed => {
                self.options.agent = match self.options.agent {
                    Agent::Codex => Agent::Claude,
                    Agent::Claude => Agent::OpenCode,
                    Agent::OpenCode => Agent::Codex,
                };
                self.options.effort = None;
                self.options.model = None;
                self.options.oss = false;
                self.options.local_provider = None;
                self.preview_offset = 0;
                self.notice = "Agent changed; overrides cleared.";
            }
            KeyCode::F(2) if pressed => {
                if self.options.agent == Agent::OpenCode {
                    self.notice = "Explicit effort is unavailable for OpenCode.";
                } else {
                    self.options.effort = match self.options.effort.as_deref() {
                        None => Some("low".into()),
                        Some("low") => Some("medium".into()),
                        Some("medium") => Some("high".into()),
                        _ => None,
                    };
                    self.preview_offset = 0;
                    self.notice = "";
                }
            }
            KeyCode::F(5) if pressed => {
                if self.decision.is_none() {
                    self.notice = "Analyze the task before opening launch review.";
                } else if cfg!(windows)
                    && self.options.prompt.encode_utf16().take(32_767).count() == 32_767
                {
                    self.notice = "Task exceeds Windows argument limits. Shorten it before launch.";
                } else {
                    self.confirming = true;
                    self.preview_offset = 0;
                }
            }
            KeyCode::F(3) if pressed && key.modifiers.is_empty() => self.insert("\n"),
            KeyCode::F(4) if pressed && key.modifiers.is_empty() => return Next::Edit,
            KeyCode::Enter
                if key
                    .modifiers
                    .intersects(KeyModifiers::SHIFT | KeyModifiers::CONTROL) =>
            {
                self.insert("\n")
            }
            KeyCode::Char('j') if ctrl && !alt => self.insert("\n"),
            KeyCode::Enter if pressed && key.modifiers.is_empty() => {
                if self.options.prompt.trim().is_empty() {
                    self.notice = "Enter a task to analyze.";
                } else {
                    let ctx = context::discover(!self.options.no_git);
                    self.decision = Some(router::classify(&self.options.prompt, &ctx));
                    self.preview_offset = 0;
                    self.notice = "";
                }
            }
            KeyCode::Left => self.cursor = self.left(),
            KeyCode::Right => self.cursor = self.right(),
            KeyCode::Home => {
                self.cursor = self.options.prompt[..self.cursor]
                    .rfind('\n')
                    .map_or(0, |i| i + 1)
            }
            KeyCode::End => {
                self.cursor += self.options.prompt[self.cursor..]
                    .find('\n')
                    .unwrap_or(self.options.prompt.len() - self.cursor)
            }
            KeyCode::Backspace if self.cursor > 0 => {
                let left = self.left();
                self.options.prompt.drain(left..self.cursor);
                self.cursor = left;
                self.edited();
            }
            KeyCode::Delete if self.cursor < self.options.prompt.len() => {
                let right = self.right();
                self.options.prompt.drain(self.cursor..right);
                self.edited();
            }
            KeyCode::PageUp => self.scroll(false),
            KeyCode::PageDown => self.scroll(true),
            KeyCode::Char(ch) if ctrl == alt && !ch.is_control() => {
                self.insert(ch.encode_utf8(&mut [0; 4]))
            }
            _ => {}
        }
        Next::Stay
    }

    fn scroll(&mut self, forward: bool) {
        self.preview_offset = if forward {
            self.preview_offset.saturating_add(self.preview_page)
        } else {
            self.preview_offset.saturating_sub(self.preview_page)
        };
    }
}

/// Parse an EDITOR/VISUAL command without invoking a shell. Quotes group an
/// argument; backslashes only escape whitespace, quotes, or another slash so
/// Windows executable paths keep their separators.
fn split_editor_command(command: &str) -> io::Result<Vec<String>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = command.chars().peekable();

    while let Some(ch) = chars.next() {
        if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            } else if ch == '\\'
                && delimiter == '"'
                && chars.peek().is_some_and(|next| matches!(next, '"' | '\\'))
            {
                current.push(chars.next().expect("peeked character"));
            } else {
                current.push(ch);
            }
        } else {
            match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    started = true;
                }
                '\\' if chars.peek().is_some_and(|next| {
                    next.is_whitespace() || matches!(next, '\'' | '"' | '\\')
                }) =>
                {
                    current.push(chars.next().expect("peeked character"));
                    started = true;
                }
                '\\' => {
                    current.push(ch);
                    started = true;
                }
                ch if ch.is_whitespace() => {
                    if started {
                        args.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                _ => {
                    current.push(ch);
                    started = true;
                }
            }
        }
    }

    if quote.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "EDITOR/VISUAL contains an unmatched quote",
        ));
    }
    if started {
        args.push(current);
    }
    if args.is_empty() || args[0].is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "EDITOR/VISUAL does not name an executable",
        ));
    }
    Ok(args)
}

struct PromptFile(PathBuf);

impl PromptFile {
    fn create(contents: &str) -> io::Result<Self> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path =
                env::temp_dir().join(format!("preagent-task-{}-{id}.txt", std::process::id()));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(mut file) => {
                    if let Err(error) = file.write_all(contents.as_bytes()) {
                        let _ = fs::remove_file(&path);
                        return Err(error);
                    }
                    return Ok(Self(path));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create a unique temporary task file",
        ))
    }

    fn read(&self) -> io::Result<String> {
        fs::read_to_string(&self.0)
    }
}

impl Drop for PromptFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn edit_prompt(contents: &str) -> io::Result<String> {
    let file = PromptFile::create(contents)?;
    let configured = env::var("VISUAL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            env::var("EDITOR")
                .ok()
                .filter(|value| !value.trim().is_empty())
        });
    let command = configured.unwrap_or_else(|| {
        if cfg!(windows) {
            "notepad.exe".to_owned()
        } else {
            "vi".to_owned()
        }
    });
    let mut args = split_editor_command(&command)?;
    let executable = args.remove(0);
    let status = Command::new(&executable).args(args).arg(&file.0).status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "editor exited with status {status}; the original task was kept"
        )));
    }
    file.read()
}

/// Break at character boundaries and keep terminal control characters out
/// of the rendered frame. The original prompt stays in Options.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut used = 0;
    for ch in text.chars() {
        if ch == '\n' {
            lines.push(String::new());
            used = 0;
            continue;
        }
        let ch = if ch == '\t' {
            ' '
        } else if ch.is_control() {
            '�'
        } else {
            ch
        };
        let size = ch.width().unwrap_or(0);
        if used + size > width {
            lines.push(String::new());
            used = 0;
        }
        lines.last_mut().unwrap().push(ch);
        used += size;
    }
    lines
}

fn line(out: &mut Stdout, row: usize, text: &str, width: usize, accent: bool) -> io::Result<()> {
    let clipped = wrap(text, width);
    if accent {
        queue!(out, SetForegroundColor(Color::Cyan))?;
    }
    queue!(out, MoveTo(1, row as u16), Print(&clipped[0]), ResetColor)
}

fn draw(out: &mut Stdout, app: &mut Workspace) -> io::Result<bool> {
    let (columns, rows) = terminal::size()?;
    let rows = usize::from(rows);
    let width = usize::from(columns).saturating_sub(2);
    queue!(out, Hide, MoveTo(0, 0), Clear(ClearType::All))?;
    if width < 42 || rows < 16 {
        queue!(out, Print("Resize terminal to 44 x 16. Esc quits."))?;
        out.flush()?;
        return Ok(false);
    }

    line(out, 1, "PREAGENT  /  TASK WORKSPACE", width, true)?;
    let effort = app.options.effort.as_deref().unwrap_or("agent default");
    let settings = format!("{} / effort: {effort}", app.options.agent.as_str());
    line(out, 2, &settings, width, false)?;

    if app.confirming {
        line(out, 4, "REVIEW LAUNCH", width, true)?;
        line(
            out,
            5,
            "Agent provider may use a paid service.",
            width,
            false,
        )?;
        let preview = agent::invocation(&app.options).display();
        let (first, last, total) = draw_preview(out, app, &preview, 7, rows - 9, width)?;
        line(
            out,
            6,
            &format!("Arguments: {first}-{last} / {total}"),
            width,
            false,
        )?;
        line(
            out,
            rows - 2,
            "F6 Launch   Esc Back   PgUp/PgDn Preview",
            width,
            true,
        )?;
    } else {
        line(out, 4, "TASK", width, true)?;
        let composer_rows = (rows.saturating_sub(13) / 2).clamp(2, 8);
        let mut marked = app.options.prompt.clone();
        marked.insert(app.cursor, '▏');
        let composer = wrap(&marked, width);
        let cursor_row = wrap(&marked[..app.cursor + '▏'.len_utf8()], width).len() - 1;
        let start = cursor_row.saturating_add(1).saturating_sub(composer_rows);
        for (i, text) in composer.iter().skip(start).take(composer_rows).enumerate() {
            line(out, 5 + i, text, width, false)?;
        }
        let result_row = 6 + composer_rows;
        if let Some(decision) = &app.decision {
            line(out, result_row, "ROUTING", width, true)?;
            let heading = format!(
                "{} / {} effort ({})",
                decision.tier.as_str(),
                decision.tier.suggested_effort(),
                decision.tier_label()
            );
            line(out, result_row + 1, &heading, width, false)?;
            let mut details = decision.review_guidance();
            details.push_str(&decision.reasons.join("; "));
            details.push_str("\n\n");
            details.push_str(&crate::prompt_review::text(decision));
            details.push_str("\n\nAgent arguments\n");
            details.push_str(&agent::invocation(&app.options).display());
            draw_preview(
                out,
                app,
                &details,
                result_row + 2,
                rows.saturating_sub(result_row + 6),
                width,
            )?;
        } else {
            line(
                out,
                result_row,
                "Enter analyzes your task locally.",
                width,
                false,
            )?;
        }
        line(out, rows - 4, app.notice, width, true)?;
        line(
            out,
            rows - 3,
            "Enter Analyze  F4 Edit  Tab Agent",
            width,
            true,
        )?;
        line(
            out,
            rows - 2,
            "F2 Effort  F3 Newline  F5 Review",
            width,
            true,
        )?;
        let footer = if app.decision.is_some() {
            "PgUp/PgDn Details  Esc Quit"
        } else {
            "Esc Quit"
        };
        line(out, rows - 1, footer, width, false)?;
    }
    out.flush()?;
    Ok(true)
}

fn draw_preview(
    out: &mut Stdout,
    app: &mut Workspace,
    text: &str,
    row: usize,
    height: usize,
    width: usize,
) -> io::Result<(usize, usize, usize)> {
    let lines = wrap(text, width);
    app.preview_page = height.max(1);
    app.preview_offset = app.preview_offset.min(lines.len().saturating_sub(height));
    for (i, text) in lines
        .iter()
        .skip(app.preview_offset)
        .take(height)
        .enumerate()
    {
        line(out, row + i, text, width, false)?;
    }
    Ok((
        app.preview_offset + 1,
        (app.preview_offset + height).min(lines.len()),
        lines.len(),
    ))
}

pub fn interact(options: Options) -> io::Result<Option<Options>> {
    let mut screen = Screen::open()?;
    let mut app = Workspace::new(options.no_git);
    app.options = options;
    let mut visible = draw(&mut screen.out, &mut app)?;
    loop {
        match event::read()? {
            Event::Key(key)
                if key.kind != KeyEventKind::Release
                    && (visible
                        || key.code == KeyCode::Esc
                        || (key.code == KeyCode::Char('c')
                            && key.modifiers.contains(KeyModifiers::CONTROL))) =>
            {
                match app.key(key) {
                    Next::Quit => {
                        screen.restore()?;
                        return Ok(None);
                    }
                    Next::Edit if visible => {
                        screen.restore()?;
                        let edited = edit_prompt(&app.options.prompt)?;
                        app.replace_prompt(&edited);
                        screen = Screen::open()?;
                    }
                    Next::Launch if visible => {
                        screen.restore().map_err(|error| {
                            io::Error::new(
                                error.kind(),
                                format!("could not restore terminal before launch: {error}"),
                            )
                        })?;
                        return Ok(Some(app.options));
                    }
                    _ => {}
                }
            }
            Event::Paste(text) if visible && !app.confirming => app.insert(&text),
            Event::Resize(..) => app.confirming = false,
            _ => continue,
        }
        visible = draw(&mut screen.out, &mut app)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn analyzes_without_launching_and_requires_separate_confirmation() {
        let mut app = Workspace::new(true);
        assert!(matches!(app.key(key(KeyCode::F(5))), Next::Stay));
        assert!(!app.confirming);
        let prompt = "The nightly job unexpectedly runs twice.\nCheck why.";
        app.insert(prompt);
        assert!(matches!(app.key(key(KeyCode::Enter)), Next::Stay));
        assert_eq!(app.decision.as_ref().unwrap().tier, router::Tier::Standard);
        assert!(matches!(app.key(key(KeyCode::F(5))), Next::Stay));
        assert!(app.confirming);
        assert!(matches!(app.key(key(KeyCode::Enter)), Next::Stay));
        assert!(matches!(
            app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::ALT)),
            Next::Stay
        ));
        assert!(matches!(app.key(key(KeyCode::Esc)), Next::Stay));
        assert!(!app.confirming);
        app.key(key(KeyCode::Char('!')));
        app.key(key(KeyCode::F(5)));
        assert!(!app.confirming);
        assert!(app.decision.is_none());
        app.key(key(KeyCode::Enter));
        app.key(key(KeyCode::F(5)));
        assert!(matches!(app.key(key(KeyCode::F(6))), Next::Launch));
        assert_eq!(app.options.prompt, format!("{prompt}!"));
        assert!(app.options.effort.is_none());
    }

    #[test]
    fn edits_unicode_and_bounds_paste_without_altering_text() {
        let mut app = Workspace::new(true);
        app.insert("é🦀");
        app.key(key(KeyCode::Left));
        app.key(key(KeyCode::Backspace));
        app.insert("中");
        app.key(key(KeyCode::F(3)));
        assert_eq!(app.options.prompt, "中\n🦀");
        app.insert("\0");
        app.insert(&"a".repeat(MAX_PROMPT_BYTES as usize));
        assert_eq!(app.options.prompt, "中\n🦀");
        assert_eq!(wrap("中\x1bX", 2), ["中", "�X"]);
    }

    #[cfg(windows)]
    #[test]
    fn oversized_windows_handoff_preserves_the_task_and_blocks_launch() {
        let mut app = Workspace::new(true);
        let prompt = "🦀".repeat(16_384);
        app.insert(&prompt);
        app.key(key(KeyCode::Enter));
        app.key(key(KeyCode::F(5)));
        assert!(!app.confirming);
        assert!(app.notice.contains("Windows argument limits"));
        assert_eq!(app.options.prompt, prompt);
    }

    #[test]
    fn agent_picker_never_applies_suggested_effort() {
        let mut app = Workspace::new(true);
        app.insert("Add a status filter to the orders list.");
        app.key(key(KeyCode::Enter));
        assert!(app.options.effort.is_none());
        app.key(key(KeyCode::F(2)));
        assert_eq!(app.options.effort.as_deref(), Some("low"));
        app.options.model = Some("local-test".into());
        app.options.oss = true;
        app.options.local_provider = Some("ollama".into());
        app.key(key(KeyCode::Tab));
        assert!(app.options.model.is_none());
        assert!(!app.options.oss);
        assert!(app.options.local_provider.is_none());
        assert_eq!(app.options.agent, Agent::Claude);
        assert!(app.options.effort.is_none());
        app.key(key(KeyCode::Tab));
        app.key(key(KeyCode::F(2)));
        assert_eq!(app.options.agent, Agent::OpenCode);
        assert!(app.options.effort.is_none());
    }
}
