use ratatui::{
    layout::Rect,
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph},
    Frame,
};
use std::collections::VecDeque;

#[derive(PartialEq)]
enum Kind {
    Command,
    Info,
    Warning,
    Error,
    Progress,
}

struct Entry {
    text: String,
    kind: Kind,
}

#[derive(Default)]
pub(super) struct History(VecDeque<Entry>);

pub(super) struct Problem {
    summary: String,
    fix: String,
}

fn known_failure(line: &str) -> Option<(&'static str, &'static str)> {
    // Prefer a concrete cause over the generic exit message printed after it.
    const RULES: &[(&[&str], &str, &str)] = &[
        (
            &[
                "required permission",
                "needs permission",
                "hyper-v access denied",
                "hyper-v permission denied",
                "not running as administrator",
                "requires administrator",
                "must be run as administrator",
                "hyper-v administrators membership",
                "administrator rights",
                "not elevated",
                "elevation cancelled",
                "access is denied",
            ],
            "Hyper-V permission denied",
            "Open PowerShell as Administrator and retry.",
        ),
        (
            &["ansible ping failed"],
            "Ansible ping failed",
            "Check SSH on the controller, then retry with I.",
        ),
    ];
    if (line.contains("ssh") || line.contains("port 22"))
        && (line.contains("timed out") || line.contains("timeout"))
    {
        return Some((
            "SSH connection timed out",
            "VMs may still be booting. Retry in ~30s.",
        ));
    }
    RULES
        .iter()
        .find(|(matches, _, _)| matches.iter().any(|phrase| line.contains(phrase)))
        .map(|(_, summary, fix)| (*summary, *fix))
}

fn nat_failure(line: &str, profile: &str) -> Problem {
    let name = line.split('\'').nth(1).unwrap_or_default();
    let subnet = line
        .split_whitespace()
        .map(|s| s.trim_matches(['(', ')', ',', '.']))
        .find(|s| {
            s.strip_suffix(".0/24")
                .is_some_and(|prefix| format!("{prefix}.0").parse::<std::net::Ipv4Addr>().is_ok())
        });
    let summary = if name.is_empty() {
        "Another NAT network already exists".into()
    } else {
        format!("Another NAT network already exists ({name})")
    };
    // Get-CompatibleLabNat accepts a matching dedicated /24 or a strict supernet.
    let fix = match subnet {
        Some(net) if name.eq_ignore_ascii_case(&format!("{profile}-nat")) => {
            format!("Reuse it with --subnet {net}")
        }
        Some(net) => format!("Expand {net} to cover both subnets."),
        None => "Use a shared NAT covering both subnets.".into(),
    };
    Problem { summary, fix }
}

impl History {
    pub(super) fn push(&mut self, kind: &str, message: &str) {
        for part in message.lines() {
            let text: String = part.chars().filter(|c| !c.is_control()).collect();
            let lower = text.trim().to_ascii_lowercase();
            let kind = match kind {
                "command" => Kind::Command,
                "warning" => Kind::Warning,
                "error" => Kind::Error,
                "progress" => Kind::Progress,
                _ if lower.starts_with("downloaded ")
                    || super::progress::percent(&lower).is_some() =>
                {
                    Kind::Progress
                }
                _ if lower.starts_with("warning") || lower.starts_with("warn:") => Kind::Warning,
                _ if known_failure(&lower).is_some()
                    || lower.contains("permission denied")
                    || lower.contains("failed")
                    || lower.starts_with("error")
                    || lower.contains("nat already exists") =>
                {
                    Kind::Error
                }
                _ => Kind::Info,
            };
            if kind == Kind::Progress
                && self
                    .0
                    .back()
                    .is_some_and(|last| last.kind == Kind::Progress)
            {
                self.0.pop_back();
            }
            self.0.push_back(Entry { text, kind });
            if self.0.len() > 1000 {
                self.0.pop_front();
            }
        }
    }

    pub(super) fn failure(&self, profile: &str, action: &str) -> Problem {
        let mut detail = None;
        let mut ping = None;
        for entry in self.0.iter().rev().take_while(|e| e.kind != Kind::Command) {
            let text = entry.text.trim();
            if text.is_empty() {
                continue;
            }
            detail.get_or_insert(text);
            let lower = text.to_ascii_lowercase();
            if lower.contains("nat already exists") || lower.contains("nat network already exists")
            {
                return nat_failure(text, profile);
            }
            if let Some((summary, fix)) = known_failure(&lower) {
                let problem = Problem {
                    summary: summary.into(),
                    fix: fix.into(),
                };
                if lower.contains("ansible ping failed") {
                    ping = Some(problem);
                } else {
                    return problem;
                }
            }
        }
        ping.unwrap_or_else(|| Problem {
            summary: detail
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{action} failed")),
            fix: "[L] Logs for details".into(),
        })
    }
}

impl Problem {
    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) {
        // Put the summary in the top border so the whole box takes three rows.
        let mut title = String::from(" Error · ");
        let limit = usize::from(area.width.saturating_sub(4));
        let summary = Line::from(self.summary.as_str());
        let mut width = title.chars().count();
        for g in summary.styled_graphemes(Style::default()) {
            width += Span::raw(g.symbol).width();
            if width > limit {
                title.push('…');
                break;
            }
            title.push_str(g.symbol);
        }
        title.push(' ');
        let block = Block::bordered()
            .title(title.red())
            .border_type(BorderType::Rounded)
            .border_style(Style::new().red())
            .padding(Padding::horizontal(1));
        let line = Line::from(vec!["Fix: ".bold(), Span::raw(self.fix.as_str())]);
        frame.render_widget(Paragraph::new(line).block(block), area);
    }
}

impl History {
    // Scroll by displayed rows so wrapped errors stay reachable at every width.
    fn rows(&self, width: usize) -> Vec<Line<'_>> {
        let mut rows = Vec::new();
        for entry in &self.0 {
            let color = match entry.kind {
                Kind::Command => Color::Cyan,
                Kind::Warning => Color::Yellow,
                Kind::Error => Color::Red,
                _ => Color::Reset,
            };
            let line = Line::from(entry.text.as_str()).fg(color);
            if line.width() <= width {
                rows.push(line);
                continue;
            }
            let mut row = String::new();
            let mut used = 0;
            for g in line.styled_graphemes(Style::default()) {
                let size = Span::raw(g.symbol).width();
                if used + size > width {
                    rows.push(Line::from(row).fg(color));
                    row = String::new();
                    used = 0;
                }
                row.push_str(g.symbol);
                used += size;
            }
            rows.push(Line::from(row).fg(color));
        }
        rows
    }

    pub(super) fn scroll(&self, screen: Rect, offset: &mut usize, key: super::KeyCode) {
        use super::KeyCode::*;
        let page = usize::from(screen.height.saturating_sub(3));
        let count = self.rows(usize::from(screen.width.saturating_sub(4))).len();
        let max = count.saturating_sub(page);
        let current = (*offset).min(max);
        *offset = match key {
            Up => (current + 1).min(max),
            Down => current.saturating_sub(1),
            PageUp => (current + page).min(max),
            PageDown => current.saturating_sub(page),
            Char('g') | Home => max,
            Char('G') | End => 0,
            _ => current,
        };
    }

    pub(super) fn draw(&self, frame: &mut Frame, offset: usize) {
        let screen = frame.area();
        let area = Rect {
            height: screen.height - 1,
            ..screen
        };
        let block = Block::bordered()
            .title(" Logs ")
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dark_gray())
            .padding(Padding::horizontal(1));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let rows = self.rows(inner.width.into());
        let page = usize::from(inner.height);
        let start = rows.len().saturating_sub(page + offset);
        for (line, rect) in rows.into_iter().skip(start).zip(inner.rows()) {
            frame.render_widget(line, rect);
        }
        frame.render_widget(
            Line::from("[Esc] Back  [↑↓] Scroll").cyan(),
            Rect::new(screen.x, area.bottom(), screen.width, 1),
        );
    }
}
