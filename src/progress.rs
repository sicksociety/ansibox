use std::{sync::mpsc, thread};

#[derive(Default)]
pub(crate) struct Progress {
    label: String,
    amount: String,
    percent: Option<u16>,
    size: Option<mpsc::Receiver<u64>>,
    total: Option<u64>,
}

// The engine reports downloaded MiB without a total. Only ask the same
// two image mirrors for metadata, never fetch a URL supplied by a log line.
fn image_size(url: &'static str) -> mpsc::Receiver<u64> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let Ok(output) = super::system_tool("curl.exe")
            .args(["-q", "-fsSIL", "--proto", "=https", "--max-time", "8", url])
            .output()
        else {
            return;
        };
        if output.status.success() {
            if let Some(bytes) = content_length(&String::from_utf8_lossy(&output.stdout)) {
                let _ = tx.send(bytes);
            }
        }
    });
    rx
}

fn content_length(headers: &str) -> Option<u64> {
    let headers = headers.replace("\r\n", "\n");
    let response = headers.trim().rsplit("\n\n").next()?;
    if response.split_whitespace().nth(1)? != "200" {
        return None;
    }
    response.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok().filter(|&n| n > 0)
        } else {
            None
        }
    })
}

pub(super) fn percent(text: &str) -> Option<u16> {
    let text = text.trim().trim_start_matches('(').trim_end_matches(')');
    let number = text
        .strip_suffix("/100%")
        .or_else(|| text.strip_suffix('%'))?;
    let value: f64 = number.trim().replace(',', ".").parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value as u16)
}

impl Progress {
    pub(crate) fn update(&mut self, kind: &str, message: &str) {
        let text = message
            .trim()
            .rsplit('\r')
            .next()
            .unwrap_or_default()
            .trim();
        if text.is_empty() {
            return;
        }
        if let Some(value) = percent(text) {
            if self.label.is_empty() {
                self.label = "Converting disk".into();
            }
            self.percent = Some(value);
            return;
        }
        if let Some(amount) = text.strip_prefix("Downloaded ") {
            self.amount = amount
                .chars()
                .filter(|c| !c.is_control())
                .take(24)
                .collect();
            return;
        }
        if !matches!(kind, "step" | "progress") {
            if matches!(kind, "ok" | "error" | "status") {
                *self = Self::default();
            }
            return;
        }

        *self = Self::default();
        self.label = if text.starts_with("Downloading debian-") {
            self.size = Some(image_size("https://cloud.debian.org/images/cloud/trixie/latest/debian-13-genericcloud-amd64.qcow2"));
            "Downloading Debian image".into()
        } else if text.starts_with("Downloading AlmaLinux-") {
            self.size = Some(image_size("https://repo.almalinux.org/almalinux/9/cloud/x86_64/images/AlmaLinux-9-GenericCloud-latest.x86_64.qcow2"));
            "Downloading AlmaLinux image".into()
        } else if text.starts_with("Converting qcow2") {
            "Converting disk to VHDX".into()
        } else if text.starts_with("Waiting for SSH") {
            "Waiting for SSH".into()
        } else if text.starts_with("Waiting for cloud-init") {
            "Waiting for cloud-init".into()
        } else if [
            "Checking ",
            "Verifying ",
            "Starting ",
            "Installing ",
            "Configuring ",
            "Creating ",
            "Generating ",
            "Removing ",
            "Requesting ",
            "Assigning ",
            "Resuming ",
            "Fetching ",
            "Finishing ",
            "Restoring ",
        ]
        .iter()
        .any(|prefix| text.starts_with(prefix))
        {
            text.lines()
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(65)
                .collect()
        } else {
            String::new()
        };
    }

    pub(crate) fn poll(&mut self) {
        if let Some(rx) = &self.size {
            if let Ok(bytes) = rx.try_recv() {
                self.total = Some(bytes);
                self.size = None;
            }
        }
        if let (Some(bytes), Some(amount)) = (self.total, self.amount.strip_suffix(" MiB")) {
            // PowerShell formats MiB with one decimal place in the host locale.
            let digits: String = amount.chars().filter(char::is_ascii_digit).collect();
            if let Ok(tenths) = digits.parse::<f64>() {
                let downloaded = (tenths / 10.0) * 1024.0 * 1024.0;
                let ratio = downloaded / bytes as f64;
                // The rounded MiB count cannot confirm completion.
                self.percent = (ratio <= 1.001).then_some((ratio * 100.0).min(99.0) as u16);
            }
        }
    }

    pub(crate) fn value(&self) -> Option<u16> {
        self.percent
    }

    pub(crate) fn message(&self, action: &str) -> String {
        let label = match self.label.as_str() {
            "" if !self.amount.is_empty() => "Downloading image",
            "" => return format!("Running {action}…"),
            label => label,
        };
        match self.percent {
            Some(p) => format!("{label}… {p}%"),
            None if !self.amount.is_empty() => format!("{label}… {}", self.amount),
            None => format!("{label}…"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_uses_final_response_size_or_keeps_mib() {
        let headers = "HTTP/1.1 302 Found\r\nContent-Length: 24\r\n\r\nHTTP/2 200\r\ncontent-length: 104857600\r\n";
        let total = content_length(headers).unwrap();
        assert_eq!(total, 100 * 1024 * 1024);
        assert_eq!(content_length("HTTP/2 200\nContent-Length: 0"), None);
        assert_eq!(content_length("HTTP/2 302\nContent-Length: 24"), None);
        let (tx, rx) = mpsc::channel();
        let mut p = Progress {
            label: "Downloading Debian image".into(),
            size: Some(rx),
            ..Progress::default()
        };
        p.update("progress", "Downloaded 94,3 MiB");
        p.poll();
        assert_eq!(p.message("start"), "Downloading Debian image… 94,3 MiB");
        tx.send(total).unwrap();
        p.poll();
        assert_eq!(p.message("start"), "Downloading Debian image… 94%");
        p.update("step", "Verifying SHA512 checksum");
        p.poll();
        assert_eq!(p.value(), None);
    }
}
