use super::{App, KeyCode};
use ratatui::{
    layout::Rect,
    style::{Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph},
    Frame,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Create,
    Start,
    Stop,
    Delete,
    Ssh,
    Ping,
    Doctor,
    Refresh,
    Profile,
    Snapshot,
    Restore,
    StartNode,
    StopNode,
    RestartNode,
    Logs,
    More,
    Quit,
    Select,
}

use Action::*;

const LAB: &[Action] = &[Create, Start, Stop, Profile, Snapshot];
const NODE: &[Action] = &[Select, Ssh, StartNode, StopNode, RestartNode];
const TOOLS: &[Action] = &[Refresh, Doctor, Ping, Logs, More, Quit];
const DANGER: &[Action] = &[Delete, Restore];

impl Action {
    fn binding(self) -> (KeyCode, &'static str) {
        use KeyCode::{Char, Enter};
        match self {
            Create => (Char('n'), "[N] Create"),
            Start => (Char('s'), "[S] Start/resume"),
            Stop => (Char('x'), "[X] Stop"),
            Delete => (KeyCode::Delete, "[Delete] Delete lab"),
            Ssh => (Enter, "[Enter] SSH"),
            Ping => (Char('i'), "[I] Ping"),
            Doctor => (Char('d'), "[D] Doctor"),
            Refresh => (Char('r'), "[R] Refresh"),
            Profile => (Char('p'), "[P] Profile"),
            Snapshot => (Char('k'), "[K] Snapshot baseline"),
            Restore => (Char('u'), "[U] Restore baseline"),
            StartNode => (Char('a'), "[A] Start selected VM"),
            StopNode => (Char('z'), "[Z] Stop selected VM"),
            RestartNode => (Char('b'), "[B] Restart selected VM"),
            Logs => (Char('l'), "[L] Logs"),
            More => (Char('?'), "[?] Help"),
            Quit => (Char('q'), "[Q] Quit"),
            Select => (KeyCode::Up, "[↑/↓] Select VM"),
        }
    }

    pub(super) fn for_key(key: KeyCode) -> Option<Self> {
        if key == KeyCode::Down {
            return Some(Select);
        }
        [LAB, NODE, TOOLS, DANGER]
            .into_iter()
            .flatten()
            .copied()
            .find(|action| action.binding().0 == key)
    }
}

impl App {
    pub(super) fn enabled(&self, action: Action) -> bool {
        match action {
            Doctor | Logs | More | Quit | Profile | Ssh | Ping | Select => true,
            Create | Delete => self.access.admin,
            Start if self.status.pending || self.status.nodes.is_empty() => self.access.admin,
            _ => self.access.hyper_v,
        }
    }

    pub(super) fn available(&self, action: Action) -> bool {
        if self.job.is_some() {
            return action == Logs;
        }
        if !self.enabled(action) {
            return false;
        }
        let nodes = &self.status.nodes;
        let selected = nodes.get(self.selected).map(|n| n.state.as_str());
        match action {
            Doctor | Logs | More | Quit | Refresh | Profile => true,
            _ if self.status_unavailable => false,
            Create => nodes.is_empty() && !self.status.pending,
            Start => true,
            Stop => nodes.iter().any(|n| n.state == "Running"),
            Delete => !nodes.is_empty() || self.status.pending,
            Select => selected.is_some(),
            StopNode => selected == Some("Running"),
            _ if self.status.pending => false,
            StartNode => matches!(selected, Some("Off" | "Stopped")),
            RestartNode | Ssh => selected == Some("Running"),
            Ping => nodes
                .iter()
                .any(|n| n.state == "Running" && n.name.ends_with("-control")),
            Snapshot | Restore => !nodes.is_empty(),
        }
    }

    pub(super) fn shortcut(&self, action: Action) -> Span<'static> {
        let label = action.binding().1;
        if self.enabled(action) {
            label.cyan()
        } else {
            label.dark_gray()
        }
    }

    pub(super) fn primary(&self) -> Vec<Action> {
        if self.job.is_some() {
            return vec![Logs];
        }
        if self.status_unavailable {
            return vec![Refresh, Doctor, Logs, More, Quit];
        }
        if self.status.pending {
            return vec![Start, Doctor, Logs, More, Quit];
        }
        if self.status.nodes.is_empty() {
            return vec![Create, Doctor, More, Quit];
        }
        if self.stopped() {
            return vec![Start, Logs, More, Quit];
        }
        [Ssh, Stop, Ping, Logs, More]
            .into_iter()
            .filter(|&a| self.available(a))
            .collect()
    }

    pub(super) fn stopped(&self) -> bool {
        !self.status.nodes.is_empty()
            && self
                .status
                .nodes
                .iter()
                .all(|n| matches!(n.state.as_str(), "Off" | "Stopped"))
    }

    pub(super) fn footer(&self) -> Line<'static> {
        let mut line = Line::default();
        for action in self.primary() {
            if !line.spans.is_empty() {
                line.push_span("   ");
            }
            let mut label = self.shortcut(action);
            if action == Start {
                label.content = if self.status.pending {
                    "[S] Resume"
                } else {
                    "[S] Start"
                }
                .into();
            }
            line.push_span(label);
        }
        line
    }

    pub(super) fn draw_help(&self, frame: &mut Frame, screen: Rect) {
        let area = super::centered(screen, 66, 16);
        let block = Block::bordered()
            .title(" Keyboard help ")
            .title_bottom(" Esc or ? to close ")
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dark_gray())
            .padding(Padding::horizontal(1));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let half = inner.width / 2;
        for (title, items, x, y) in [
            ("Lab", LAB, 0, 0),
            ("Node", NODE, half, 0),
            ("Tools", TOOLS, 0, 7),
            ("Danger", DANGER, half, 7),
        ] {
            let mut lines = vec![Line::from(title).bold()];
            lines.extend(items.iter().map(|&a| Line::from(self.shortcut(a))));
            let area = Rect::new(inner.x + x, inner.y + y, half, lines.len() as u16);
            frame.render_widget(Paragraph::new(lines), area);
        }
        let logs = [
            "Logs".bold(),
            "[↑/↓] Scroll   [g/G] Ends".cyan(),
            "[PgUp/PgDn] Page  [Esc] Back".cyan(),
        ];
        frame.render_widget(
            Paragraph::new(logs.into_iter().map(Line::from).collect::<Vec<_>>()),
            Rect::new(inner.x + half, inner.y + 11, half, 3),
        );
    }
}
