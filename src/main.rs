mod feedback;
use feedback::{History, Problem};
mod progress;
mod shortcuts;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use progress::Progress;
use ratatui::{
    layout::{Constraint::*, Layout, Margin, Rect},
    style::{Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, Cell, Padding, Paragraph, Row, Table, TableState, Wrap},
    Frame,
};
use serde::Deserialize;
use shortcuts::Action;
use std::{
    env, fs,
    io::{self, BufRead, BufReader, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

const ENGINE: &[u8] = include_bytes!(env!("ANSIBOX_ENGINE"));
const TEMPLATES: [&str; 3] = ["small", "standard", "enterprise"];

fn system_tool(tool: &str) -> Command {
    let system = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Command::new(PathBuf::from(system).join("System32").join(tool))
}

fn powershell(path: &Path, args: &[String]) -> Command {
    let mut command = system_tool("WindowsPowerShell/v1.0/powershell.exe");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "RemoteSigned", "-File"])
        .arg(path)
        .args(args);
    command
}

#[derive(Clone, Copy)]
struct Access {
    admin: bool,
    hyper_v: bool,
}

impl Access {
    fn current() -> Self {
        let check = r#"
            $user = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
            if ($user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'admin' }
            elseif ($user.IsInRole([Security.Principal.SecurityIdentifier]'S-1-5-32-578')) { 'hyper-v' }
        "#;
        let result = system_tool("WindowsPowerShell/v1.0/powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", check])
            .output();
        let role = result
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default();
        Self {
            admin: role == "admin",
            hyper_v: matches!(role.as_str(), "admin" | "hyper-v"),
        }
    }
}

fn state_cell(state: &str) -> Cell<'static> {
    match state {
        "Running" => Cell::from("● Running").green(),
        "Off" | "Stopped" => Cell::from("● Stopped").dark_gray(),
        "Starting" => Cell::from("◌ Starting").yellow(),
        "Error" | "Critical" => Cell::from("● Error").red(),
        other if other.ends_with("Critical") => Cell::from("● Error").red(),
        other => Cell::from(format!("◌ {other}")).yellow(),
    }
}

#[derive(Deserialize)]
struct Node {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "State")]
    state: String,
    #[serde(rename = "IP")]
    ip: String,
    #[serde(rename = "CPUs")]
    cpus: u32,
    #[serde(rename = "MemoryMB")]
    memory: u32,
}

#[derive(Default, Deserialize)]
struct Status {
    subnet: String,
    pending: bool,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Update {
    message: String,
    #[serde(rename = "type")]
    kind: String,
    data: Option<Status>,
}

enum Message {
    Event(Update),
    Text(String),
    Done(bool),
}

fn dashboard_command(script: &Path, args: &[String]) -> Command {
    let mut command = powershell(script, args);
    // The dashboard is interactive even though the worker's stdin is closed.
    command.args(["--events", "--uac"]);
    command
}

fn run_job(script: &Path, args: &[String], tx: &Sender<Message>) -> io::Result<bool> {
    let mut child = dashboard_command(script, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().unwrap();
    let errors = tx.clone();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = errors.send(Message::Text(line));
        }
    });
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        let message = match serde_json::from_str(&line) {
            Ok(update) => Message::Event(update),
            Err(_) => Message::Text(line),
        };
        let _ = tx.send(message);
    }
    let status = child.wait()?;
    let _ = reader.join();
    Ok(status.success())
}

#[derive(Default)]
enum Mode {
    #[default]
    Home,
    More,
    Confirm(String),
    Profile(String),
    Create(usize),
    Logs {
        offset: usize,
    },
}

struct App {
    script: PathBuf,
    profile: String,
    status: Status,
    progress: Progress,
    access: Access,
    notice: String,
    status_unavailable: bool,
    selected: usize,
    mode: Mode,
    job: Option<(String, Receiver<Message>)>,
    log: History,
    error: Option<Problem>,
    viewport: Rect,
}

fn too_small(area: Rect) -> bool {
    area.width < 60 || area.height < 16
}

fn centered(screen: Rect, width: u16, height: u16) -> Rect {
    let width = screen.width.min(width);
    let height = screen.height.min(height);
    Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    )
}

impl App {
    fn new(script: PathBuf, access: Access) -> Self {
        Self {
            script,
            profile: "lab".into(),
            status: Status::default(),
            progress: Progress::default(),
            access,
            notice: String::new(),
            status_unavailable: false,
            selected: 0,
            mode: Mode::Home,
            job: None,
            log: History::default(),
            error: None,
            viewport: Rect::default(),
        }
    }

    fn refresh(&mut self) {
        if self.access.hyper_v {
            self.start(self.args("status"));
        } else {
            self.status_unavailable = true;
            self.notice = "Open PowerShell as Administrator to load your lab.".into();
        }
    }

    fn args(&self, action: &str) -> Vec<String> {
        vec![action.into(), "--profile".into(), self.profile.clone()]
    }

    fn start(&mut self, args: Vec<String>) {
        let action = args[0].clone();
        self.log.push("command", &format!("› {}", args.join(" ")));
        let (tx, rx) = mpsc::channel();
        let script = self.script.clone();
        self.job = Some((action, rx));
        thread::spawn(move || {
            let success = run_job(&script, &args, &tx).unwrap_or_else(|err| {
                let _ = tx.send(Message::Text(err.to_string()));
                false
            });
            let _ = tx.send(Message::Done(success));
        });
    }

    fn poll(&mut self) {
        while let Some(message) = self.job.as_ref().and_then(|(_, rx)| rx.try_recv().ok()) {
            match message {
                Message::Event(event) => {
                    self.log.push(&event.kind, &event.message);
                    if self.job.as_ref().is_some_and(|(name, _)| name != "ping") {
                        self.progress.update(&event.kind, &event.message);
                    }
                    if event.kind == "warning"
                        && (event.message.starts_with("Provisioning pending for ")
                            || event.message.starts_with("Provisioning is pending"))
                    {
                        self.status.pending = true;
                    }
                    if let Some(status) = event.data {
                        self.selected = self.selected.min(status.nodes.len().saturating_sub(1));
                        self.status = status;
                        self.status_unavailable = false;
                    }
                }
                Message::Text(text) => {
                    self.log.push("text", &text);
                    self.progress.update("text", &text);
                }
                Message::Done(ok) => {
                    let (action, _) = self.job.take().unwrap();
                    self.finish(&action, ok);
                }
            }
        }
        self.progress.poll();
    }

    fn finish(&mut self, action: &str, ok: bool) {
        self.progress = Progress::default();
        self.error = None;
        self.notice.clear();
        if !ok {
            if action == "status" {
                self.status_unavailable = true;
            }
            self.error = Some(self.log.failure(&self.profile, action));
            self.log.push("error", &format!("{action} failed"));
        } else if action == "delete" {
            self.status = Status::default();
            self.status_unavailable = false;
            self.selected = 0;
        } else if !matches!(action, "status" | "start" | "stop" | "restart" | "ssh") {
            self.notice = format!("{action} completed.");
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let screen = frame.area();
        if too_small(screen) {
            frame.render_widget(
                Line::from("Terminal too small (need 60x16)").centered(),
                centered(screen, screen.width, 1),
            );
            return;
        }
        match &self.mode {
            Mode::Logs { offset } => return self.log.draw(frame, *offset),
            Mode::More => return self.draw_help(frame, screen),
            Mode::Confirm(action) => return self.draw_confirmation(frame, screen, action),
            _ => {}
        }
        let mut area = screen.inner(Margin::new(1, 1));
        area.width = area.width.min(72);
        let [banner, header, _, body] = Layout::vertical([
            Length(u16::from(!self.access.admin)),
            Length(1),
            Length(1),
            Min(0),
        ])
        .areas(area);
        if !self.access.admin {
            let warning = if self.access.hyper_v {
                "Not running as Administrator. Setup needs elevation."
            } else {
                "Not running as Administrator. Hyper-V actions will fail."
            };
            frame.render_widget(Line::from(warning).yellow(), banner);
        }
        let mut title = Line::from(vec![
            "AnsiBox".cyan().bold(),
            "  ·  ".dark_gray(),
            self.profile.as_str().into(),
        ]);
        if !self.status.subnet.is_empty() {
            title.push_span(format!("  ·  {}.0/24", self.status.subnet).dark_gray());
        }
        frame.render_widget(title, header);

        let height = match self.status.nodes.len() {
            0 if self.job.is_some() => 0,
            0 => 5,
            count => count as u16 + 3,
        };
        // Status and progress share the table's width. A failure replaces the bar.
        let detail_height = if self.error.is_some() { 3 } else { 1 };
        let [nodes, status, detail, footer, _] = Layout::vertical([
            Length(height.min(body.height.saturating_sub(2 + detail_height))),
            Length(1),
            Length(detail_height),
            Length(1),
            Min(0),
        ])
        .areas(body);
        if !nodes.is_empty() {
            self.draw_nodes(frame, nodes);
        }
        let (message, keys) = self.prompt();
        frame.render_widget(Line::from(message), status);
        if let Some(problem) = &self.error {
            problem.draw(frame, detail);
        } else if let Some(percent) = self.progress.value() {
            let width = usize::from(detail.width);
            let filled = width * usize::from(percent) / 100;
            let gauge = Line::from(vec![
                "━".repeat(filled).cyan(),
                "─".repeat(width - filled).dark_gray(),
            ]);
            frame.render_widget(gauge, detail);
        }
        frame.render_widget(keys, footer);
    }

    fn draw_nodes(&self, frame: &mut Frame, area: Rect) {
        let border = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dark_gray())
            .padding(Padding::horizontal(1));
        let inner = border.inner(area);
        frame.render_widget(border, area);

        if self.status.nodes.is_empty() {
            let message = if self.status_unavailable {
                "VM status unavailable"
            } else if self.status.pending {
                "Waiting for virtual machines"
            } else if !self.access.admin {
                "No lab yet. Create requires Administrator access."
            } else {
                "No lab yet. Press N to create one"
            };
            let [_, center, _] = Layout::vertical([Fill(1), Length(1), Fill(1)]).areas(inner);
            frame.render_widget(Line::from(message).centered(), center);
            return;
        }

        let columns = match area.width {
            72.. => 5,
            62.. => 3,
            _ => 2,
        };
        let widths = [Length(18), Length(12), Length(15), Length(4), Length(9)];
        let header = ["Name", "State", "IP", "CPU", "RAM"];
        let rows = self.status.nodes.iter().map(|node| {
            let cells = [
                Cell::from(node.name.as_str()),
                state_cell(&node.state),
                Cell::from(node.ip.as_str()),
                Cell::from(node.cpus.to_string()),
                Cell::from(format!("{} MB", node.memory)),
            ];
            Row::new(cells.into_iter().take(columns))
        });
        let table = Table::new(rows, &widths[..columns])
            .column_spacing(2)
            .header(Row::new(header.into_iter().take(columns)).dark_gray())
            .highlight_symbol("› ".cyan());
        let mut state = TableState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(table, inner, &mut state);
    }

    fn draw_confirmation(&self, frame: &mut Frame, screen: Rect, action: &str) {
        let count = self.status.nodes.len();
        let target = match count {
            0 => "unfinished setup".to_owned(),
            1 => "1 VM".to_owned(),
            _ => format!("all {count} VMs"),
        };
        let message = if action == "delete" {
            format!("Delete lab '{}' and {target}?", self.profile)
        } else {
            format!("Restore baseline for {target} in '{}'?", self.profile)
        };
        let mut lines = vec![Line::from(message)];
        if action == "restore" {
            lines.push(Line::from("Changes since the baseline will be lost.").dark_gray());
        }
        lines.push(Line::from(vec![
            "[y] Yes  ".into(),
            "[n] No".cyan().bold(),
            "  (default)".dark_gray(),
        ]));
        let block = Block::bordered()
            .title(" Confirm ")
            .border_type(BorderType::Rounded)
            .border_style(Style::new().yellow())
            .padding(Padding::horizontal(1));
        let width = screen.width.min(64);
        let height = lines
            .iter()
            .map(|line| line.width().div_ceil(usize::from(width - 4)))
            .sum::<usize>() as u16
            + 2;
        let area = centered(screen, width, height);
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block),
            area,
        );
    }

    fn prompt(&self) -> (String, Line<'static>) {
        match &self.mode {
            Mode::Create(i) => {
                let specs = [
                    "Debian · 2 nodes · 1 CPU · 1 GB each",
                    "Debian · 3 nodes · 2 CPUs · 1 GB each",
                    "AlmaLinux · 4 nodes · 2 CPUs · 2 GB each",
                ];
                (
                    format!("{}  ·  {}", TEMPLATES[*i], specs[*i]),
                    Line::from("[←/→] Template   [Enter] Create   [Esc] Cancel").cyan(),
                )
            }
            Mode::Profile(name) => (
                format!("Profile  {name}▏"),
                Line::from("[Enter] Select   [Esc] Cancel").cyan(),
            ),
            _ => {
                let message = match &self.job {
                    Some((action, _)) => self.progress.message(action),
                    None => self.summary(),
                };
                (message, self.footer())
            }
        }
    }

    fn summary(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        if self.status_unavailable {
            return "Press R to refresh VM status.".into();
        }
        if self.status.pending {
            if self.error.is_some() {
                return "Provisioning paused".into();
            }
            return if self.access.admin {
                "Provisioning pending. Press S to resume.".into()
            } else {
                "Run PowerShell as Administrator to resume setup.".into()
            };
        }
        let nodes = &self.status.nodes;
        if nodes.is_empty() {
            return if self.error.is_some() {
                "Action failed"
            } else {
                "Ready"
            }
            .into();
        }
        if self.stopped() {
            return "Lab stopped".into();
        }
        let running = nodes.iter().filter(|n| n.state == "Running").count();
        format!("{running} of {} VMs running", nodes.len())
    }

    fn key(&mut self, key: KeyCode) -> io::Result<bool> {
        self.error = None;
        if key == KeyCode::Esc {
            self.mode = Mode::Home;
            return Ok(false);
        }
        let key = match key {
            KeyCode::Char(c) if !matches!(self.mode, Mode::Profile(_) | Mode::Logs { .. }) => {
                KeyCode::Char(c.to_ascii_lowercase())
            }
            other => other,
        };
        match &mut self.mode {
            Mode::Logs { offset } => self.log.scroll(self.viewport, offset, key),
            Mode::Profile(name) => match key {
                KeyCode::Char(c) if c.is_ascii_alphanumeric() => name.push(c),
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Enter if !name.is_empty() => {
                    self.profile = name.clone();
                    self.status = Status::default();
                    self.selected = 0;
                    self.mode = Mode::Home;
                    self.refresh();
                }
                _ => {}
            },
            Mode::Create(i) => match key {
                KeyCode::Left => *i = (*i + 2) % 3,
                KeyCode::Right => *i = (*i + 1) % 3,
                KeyCode::Enter => {
                    let template = TEMPLATES[*i];
                    let mut args = self.args("start");
                    args.extend(["--template".into(), template.into()]);
                    self.mode = Mode::Home;
                    self.start(args);
                }
                _ => {}
            },
            Mode::Confirm(action) => {
                if key == KeyCode::Char('y') {
                    let action = action.clone();
                    let mut args = self.args(&action);
                    args.push("--force".into());
                    self.mode = Mode::Home;
                    self.start(args);
                } else if matches!(key, KeyCode::Char('n') | KeyCode::Enter) {
                    self.mode = Mode::Home;
                }
            }
            Mode::Home | Mode::More => {
                let Some(action) = Action::for_key(key).filter(|&a| self.available(a)) else {
                    return Ok(false);
                };
                if action == Action::More {
                    self.mode = if matches!(self.mode, Mode::More) {
                        Mode::Home
                    } else {
                        Mode::More
                    };
                    return Ok(false);
                }
                self.mode = Mode::Home;
                match action {
                    Action::Select => {
                        self.selected = if key == KeyCode::Up {
                            self.selected.saturating_sub(1)
                        } else {
                            (self.selected + 1).min(self.status.nodes.len().saturating_sub(1))
                        };
                    }
                    Action::Quit => return Ok(true),
                    Action::Logs => self.mode = Mode::Logs { offset: 0 },
                    Action::Profile => self.mode = Mode::Profile(String::new()),
                    Action::Create => self.mode = Mode::Create(1),
                    Action::Delete => self.mode = Mode::Confirm("delete".into()),
                    Action::Restore => self.mode = Mode::Confirm("restore".into()),
                    Action::Start => self.start(self.args("start")),
                    Action::Stop => self.start(self.args("stop")),
                    Action::Refresh => self.refresh(),
                    Action::Ping => self.start(self.args("ping")),
                    Action::Doctor => self.start(self.args("doctor")),
                    Action::Snapshot => self.start(self.args("snapshot")),
                    Action::StartNode | Action::StopNode | Action::RestartNode => {
                        let command = match action {
                            Action::StartNode => "start",
                            Action::StopNode => "stop",
                            _ => "restart",
                        };
                        let mut args = self.args(command);
                        args.extend([
                            "--node".into(),
                            self.status.nodes[self.selected].name.clone(),
                        ]);
                        self.start(args);
                    }
                    // The terminal loop handles the interactive SSH handoff.
                    Action::Ssh | Action::More => {}
                }
            }
        }
        Ok(false)
    }

    fn ssh(&mut self) {
        let mut args = self.args("ssh");
        args.extend([
            "--node".into(),
            self.status.nodes[self.selected].name.clone(),
        ]);
        self.log.push("command", &format!("› {}", args.join(" ")));
        let mut failed = false;
        // Forward SSH prompts immediately while keeping connection diagnostics for Logs.
        let result = powershell(&self.script, &args)
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                let mut stderr = child.stderr.take().unwrap();
                let mut buf = [0; 4096];
                let mut diagnostic = Vec::new();
                loop {
                    let n = stderr.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    let _ = io::stderr().write_all(&buf[..n]);
                    diagnostic.extend_from_slice(&buf[..n.min(8192 - diagnostic.len())]);
                }
                for line in String::from_utf8_lossy(&diagnostic).lines() {
                    if line.starts_with("ssh:") || line.contains("Permission denied") {
                        self.log.push("error", line);
                        failed = true;
                    }
                }
                child.wait()
            });
        match result {
            Ok(status) => self.finish("ssh", status.success() && !failed),
            Err(err) => {
                self.log.push("error", &err.to_string());
                self.finish("ssh", false);
            }
        }
    }
}

fn dashboard(path: PathBuf) -> io::Result<()> {
    let mut app = App::new(path, Access::current());
    app.refresh();
    let mut terminal = ratatui::init();
    loop {
        app.poll();
        app.viewport = terminal.draw(|frame| app.draw(frame))?.area;
        if app.job.is_some() && !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Resize(width, height) => terminal.resize(Rect::new(0, 0, width, height))?,
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if too_small(app.viewport) {
                    app.error = None;
                    if key.code == KeyCode::Esc {
                        app.mode = Mode::Home;
                    }
                    continue;
                }
                if key.code == KeyCode::Enter
                    && matches!(app.mode, Mode::Home | Mode::More)
                    && app.available(Action::Ssh)
                {
                    app.mode = Mode::Home;
                    app.error = None;
                    ratatui::restore();
                    app.ssh();
                    terminal = ratatui::init();
                } else if app.key(key.code)? {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
}

fn main() -> io::Result<ExitCode> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args == ["--version"] {
        println!("AnsiBox {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    let folder = tempfile::Builder::new().prefix("ansibox-").tempdir()?;
    let script = folder.path().join("ansibox.ps1");
    fs::write(&script, ENGINE)?;
    if args.is_empty() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        let result = dashboard(script);
        ratatui::restore();
        result?;
        return Ok(ExitCode::SUCCESS);
    }
    let status = powershell(&script, &args).status()?;
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};
    const ADMIN: Access = Access {
        admin: true,
        hyper_v: true,
    };

    #[test]
    fn dashboard_status_allows_uac_and_waits_for_manual_retry_after_failure() {
        let mut app = App::new(PathBuf::from("ansibox.ps1"), ADMIN);
        let command = dashboard_command(&app.script, &app.args("status"));
        assert!(command.get_args().any(|arg| arg == "--uac"));
        assert!(!command.get_args().any(|arg| arg == "--no-elevate"));
        let (tx, rx) = mpsc::channel();
        app.job = Some(("status".into(), rx));
        tx.send(Message::Done(false)).unwrap();
        app.poll();
        assert!(app.job.is_none());
        assert!(app.summary().contains("Press R"));
        let home = screen(&app, 80, 24);
        assert!(home.contains("VM status unavailable") && !home.contains("No lab yet"));
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .chunks(width as usize)
            .map(|row| {
                row.iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_owned()
    }

    #[test]
    fn empty_home_hides_logs_and_distinguishes_pending_setup() {
        let mut app = App::new(PathBuf::new(), ADMIN);
        app.status.subnet = "172.16.10".into();
        app.log.push("step", "(94.33/100%)");
        let empty = screen(&app, 80, 24);
        assert!(empty.contains("No lab yet. Press N to create one"));
        assert!(!empty.contains("94.33") && !empty.contains("Activity"));
        assert_eq!(empty.lines().filter(|line| line.contains('[')).count(), 1);
        app.key(KeyCode::Char('l')).unwrap();
        assert!(screen(&app, 80, 24).contains("94.33"));
        app.key(KeyCode::Esc).unwrap();
        app.status.pending = true;
        assert!(screen(&app, 80, 24).contains("Press S to resume"));
    }

    fn lab() -> App {
        let mut app = App::new(PathBuf::new(), ADMIN);
        app.status.subnet = "172.16.10".into();
        for (index, name) in ["lab-control", "lab-node1", "lab-node2"].iter().enumerate() {
            app.status.nodes.push(Node {
                name: name.to_string(),
                state: "Running".into(),
                ip: format!("172.16.10.{}", index + 2),
                cpus: 2,
                memory: 1024,
            });
        }
        app
    }

    #[test]
    fn compact_home_keeps_the_same_columns_on_wide_terminals() {
        let mut app = lab();
        let home = screen(&app, 80, 24);
        assert_eq!(home, screen(&app, 200, 50));
        assert!(home.contains("AnsiBox  ·  lab  ·  172.16.10.0/24"));
        assert!(home.contains("› lab-control") && home.contains("1024 MB"));
        assert!(home.contains("3 of 3 VMs running"));
        app.key(KeyCode::Down).unwrap();
        assert!(screen(&app, 80, 24).contains("› lab-node1"));
    }

    #[test]
    fn renders_status_and_handles_small_terminals() {
        let mut app = App::new(PathBuf::new(), ADMIN);
        let update: Update = serde_json::from_str(r#"{"type":"status","message":"demo","data":{"subnet":"10.1.2","pending":true,"nodes":[{"Name":"demo-control","State":"Running","IP":"10.1.2.2","OS":"Debian","CPUs":2,"MemoryMB":1024}]}}"#).unwrap();
        app.status = update.data.unwrap();
        let home = screen(&app, 100, 28);
        assert!(home.contains("demo-control") && home.contains("10.1.2.2"));
        assert!(!screen(&app, 35, 9).is_empty());
    }

    #[test]
    fn destructive_actions_require_confirmation() {
        let mut app = lab();
        for key in [KeyCode::Delete, KeyCode::Char('u')] {
            app.key(key).unwrap();
            assert!(matches!(app.mode, Mode::Confirm(_)));
            app.key(KeyCode::Esc).unwrap();
            assert!(matches!(app.mode, Mode::Home));
            assert!(app.job.is_none());
        }
    }

    #[test]
    fn status_colors_are_confined_to_state_cells() {
        use ratatui::style::Color;
        let mut app = lab();
        for (state, label, color) in [
            ("Running", "● Running", Color::Green),
            ("Off", "● Stopped", Color::DarkGray),
            ("RunningCritical", "● Error", Color::Red),
            ("Starting", "◌ Starting", Color::Yellow),
        ] {
            app.status.nodes[0].state = state.into();
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|f| app.draw(f)).unwrap();
            let buffer = terminal.backend().buffer();
            let cell = |symbol: &str| {
                buffer
                    .content()
                    .iter()
                    .find(|c| c.symbol() == symbol)
                    .unwrap()
                    .fg
            };
            assert_eq!(cell(label.split_whitespace().next().unwrap()), color);
            assert_eq!(cell("›"), Color::Cyan);
            assert_eq!(buffer[(5, 5)].fg, Color::Reset);
            assert!(screen(&app, 80, 24).contains(label));
        }
    }

    #[test]
    fn footer_and_overlay_share_unique_bindings() {
        let mut app = lab();
        assert_eq!(
            app.footer().to_string(),
            "[Enter] SSH   [X] Stop   [I] Ping   [L] Logs   [?] Help"
        );
        app.key(KeyCode::Char('?')).unwrap();
        let more = screen(&app, 80, 24);
        assert!(more.contains("[P] Profile") && more.contains("[K] Snapshot baseline"));
        assert!(more.contains("[X] Stop"));
        app.key(KeyCode::Char('p')).unwrap();
        assert!(matches!(app.mode, Mode::Profile(_)));
        app.key(KeyCode::Esc).unwrap();
        for node in &mut app.status.nodes {
            node.state = "Off".into();
        }
        assert_eq!(
            app.footer().to_string(),
            "[S] Start   [L] Logs   [?] Help   [Q] Quit"
        );
        app.status.nodes.clear();
        assert_eq!(
            app.footer().to_string(),
            "[N] Create   [D] Doctor   [?] Help   [Q] Quit"
        );
        app.status.pending = true;
        assert!(app.primary().contains(&Action::Start));
        assert!(!app.primary().contains(&Action::Create));
    }

    #[test]
    fn conversion_updates_one_bar_and_preserves_the_transcript() {
        let mut app = App::new(PathBuf::new(), ADMIN);
        let (tx, rx) = mpsc::channel();
        app.job = Some(("start".into(), rx));
        tx.send(Message::Event(Update {
            kind: "step".into(),
            message: "Converting qcow2 -> VHDX (one time)".into(),
            data: None,
        }))
        .unwrap();
        tx.send(Message::Text("   (94.33/100%)".into())).unwrap();
        app.poll();
        assert!(screen(&app, 80, 24).contains("Converting disk to VHDX… 94%"));
        tx.send(Message::Event(Update {
            kind: "step".into(),
            message: "(95.33/100%)".into(),
            data: None,
        }))
        .unwrap();
        app.poll();
        let home = screen(&app, 80, 24);
        assert!(home.contains("95%") && !home.contains("94") && !home.contains("/100%"));
        assert_eq!(home.lines().filter(|line| line.contains('━')).count(), 1);
        assert_eq!(app.footer().to_string(), "[L] Logs");
        app.key(KeyCode::Char('l')).unwrap();
        let logs = screen(&app, 80, 24);
        assert!(!logs.contains("94.33/100%") && logs.contains("95.33/100%"));
        app.key(KeyCode::Esc).unwrap();
        tx.send(Message::Event(Update {
            kind: "warning".into(),
            message: "Provisioning is pending. To retry, run: start".into(),
            data: None,
        }))
        .unwrap();
        tx.send(Message::Done(false)).unwrap();
        app.poll();
        assert!(!screen(&app, 80, 24).contains('━'));
        assert!(app.primary().contains(&Action::Start));
    }

    #[test]
    fn restricted_keys_are_dim_and_do_not_dispatch() {
        let mut app = App::new(
            PathBuf::new(),
            Access {
                admin: false,
                hyper_v: false,
            },
        );
        app.refresh();
        let home = screen(&app, 80, 24);
        assert_eq!(
            home.matches("Not running as Administrator. Hyper-V actions will fail.")
                .count(),
            1
        );
        assert_eq!(
            app.shortcut(Action::Refresh).style.fg,
            Some(ratatui::style::Color::DarkGray)
        );
        for key in ['r', 's', 'n', 'x'] {
            app.key(KeyCode::Char(key)).unwrap();
            assert!(app.job.is_none() && matches!(app.mode, Mode::Home));
        }
        let mut member = lab();
        member.access.admin = false;
        assert!(member.enabled(Action::Stop));
        assert!(member.enabled(Action::Refresh));
        member.key(KeyCode::Delete).unwrap();
        assert!(matches!(member.mode, Mode::Home));
        assert!(!member.enabled(Action::Create));
    }
}
