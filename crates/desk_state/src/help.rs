// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Help menu (the Rust twin of `Sources/FeatureShell/Help.swift`, parity B4): the project's pages and Colima's documentation in the
//! browser, Show Logs (the app's own log folder) and Copy Diagnostics (versions and the machines' shape; never a path with the person's
//! home or name).

use desk_model::{ContainerRuntime, Machine, MachineStatus, VmType};

/// One item of the Help menu, in the Swift order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HelpItem {
    Help,
    ColimaDocs,
    ReportBug,
    RequestFeature,
    ShowLogs,
    CopyDiagnostics,
}

impl HelpItem {
    pub const ALL: [HelpItem; 6] = [
        HelpItem::Help,
        HelpItem::ColimaDocs,
        HelpItem::ReportBug,
        HelpItem::RequestFeature,
        HelpItem::ShowLogs,
        HelpItem::CopyDiagnostics,
    ];

    pub fn title(self) -> &'static str {
        match self {
            HelpItem::Help => "Colima Desk Help",
            HelpItem::ColimaDocs => "Colima Documentation",
            HelpItem::ReportBug => "Report a Bug",
            HelpItem::RequestFeature => "Request a Feature",
            HelpItem::ShowLogs => "Show Logs",
            HelpItem::CopyDiagnostics => "Copy Diagnostics",
        }
    }

    /// The page the item opens in the browser; none for the two that act on this computer. The project's own pages carry the campaign
    /// tag `help` (the Swift app's `BrandLinks.help`).
    pub fn url(self) -> Option<String> {
        let tagged = |path: &str, label: &str| {
            let base = if path.is_empty() {
                crate::about::REPO.to_string()
            } else {
                format!("{}/{path}?labels={label}", crate::about::REPO)
            };
            let sep = if base.contains('?') { '&' } else { '?' };
            format!(
                "{base}{sep}utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github"
            )
        };
        match self {
            HelpItem::Help => Some(tagged("", "")),
            HelpItem::ColimaDocs => Some(crate::about::COLIMA_DOCS.to_string()),
            HelpItem::ReportBug => Some(tagged("issues/new", "bug")),
            HelpItem::RequestFeature => Some(tagged("issues/new", "enhancement")),
            HelpItem::ShowLogs | HelpItem::CopyDiagnostics => None,
        }
    }
}

/// What the toast says after Copy Diagnostics.
pub const COPIED: &str = "Copied diagnostics: versions only, no file paths or names.";

/// A machine and the Docker version of its engine (none when stopped or unreadable).
#[derive(Clone, Debug, PartialEq)]
pub struct MachineFacts {
    pub machine: Machine,
    pub docker: Option<String>,
}

/// The text Copy Diagnostics puts on the clipboard: the app, the system and Colima, where `docker` in a terminal points, then a line
/// per machine. No path, no user name.
pub fn diagnostics_text(
    app: &str,
    system: &str,
    colima: Option<&str>,
    docker_words: Option<&str>,
    machines: &[MachineFacts],
) -> String {
    let mut lines = vec![
        format!("Colima Desk {app}"),
        system.to_string(),
        format!("Colima {}", colima.unwrap_or("not found")),
    ];
    if let Some(words) = docker_words.filter(|w| !w.is_empty()) {
        lines.push(format!("docker commands use: {words}"));
    }
    if machines.is_empty() {
        lines.push("Machines: none".into());
    }
    for facts in machines {
        let m = &facts.machine;
        let gb = m.memory_bytes as f64 / (1u64 << 30) as f64;
        let memory = if gb.round() == gb {
            format!("{}", gb as i64)
        } else {
            format!("{gb:.1}")
        };
        let status = match m.status {
            MachineStatus::Running => "running",
            MachineStatus::Stopped => "stopped",
            MachineStatus::Starting => "starting",
            MachineStatus::Stopping => "stopping",
            MachineStatus::Error => "error",
        };
        let vm = match m.vm_type {
            VmType::Vz => "vz",
            VmType::Qemu => "qemu",
            VmType::Krunkit => "krunkit",
        };
        let runtime = match m.runtime {
            ContainerRuntime::Docker => "docker",
            ContainerRuntime::Containerd => "containerd",
            ContainerRuntime::Incus => "incus",
        };
        let mut line = format!(
            "Machine {}: {status}, {vm}, {runtime}, {}, {} CPUs, {memory} GB",
            m.name, m.arch, m.cpus
        );
        if m.kubernetes {
            line.push_str(", Kubernetes");
        }
        if let Some(version) = &facts.docker {
            line.push_str(&format!(", Docker {version}"));
        }
        lines.push(line);
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(name: &str, status: MachineStatus, memory_gb: f64) -> Machine {
        let mut m = Machine::new(name, status);
        m.memory_bytes = (memory_gb * (1u64 << 30) as f64) as i64;
        m
    }

    #[test]
    fn case_shell_49_the_help_menu_has_the_swift_items_and_links() {
        let titles: Vec<_> = HelpItem::ALL.iter().map(|i| i.title()).collect();
        assert_eq!(
            titles,
            [
                "Colima Desk Help",
                "Colima Documentation",
                "Report a Bug",
                "Request a Feature",
                "Show Logs",
                "Copy Diagnostics"
            ]
        );
        let bug = HelpItem::ReportBug.url().unwrap();
        assert!(bug.contains(
            "/issues/new?labels=bug&utm_source=colima-desk&utm_medium=app&utm_campaign=help"
        ));
        assert!(HelpItem::Help
            .url()
            .unwrap()
            .contains("?utm_source=colima-desk"));
        assert_eq!(
            HelpItem::ColimaDocs.url().unwrap(),
            crate::about::COLIMA_DOCS
        );
        // The two that act on this computer open no page.
        assert_eq!(HelpItem::ShowLogs.url(), None);
        assert_eq!(HelpItem::CopyDiagnostics.url(), None);
    }

    #[test]
    fn case_shell_50_the_diagnostics_have_versions_and_the_machines_and_no_paths() {
        let mut work = machine("work", MachineStatus::Stopped, 4.0);
        work.kubernetes = true;
        let text = diagnostics_text(
            "0.3.0",
            "macos aarch64",
            Some("0.8.1"),
            Some("default"),
            &[
                MachineFacts {
                    machine: machine("default", MachineStatus::Running, 2.5),
                    docker: Some("27.3.1".into()),
                },
                MachineFacts {
                    machine: work,
                    docker: None,
                },
            ],
        );
        assert_eq!(
            text,
            "Colima Desk 0.3.0\nmacos aarch64\nColima 0.8.1\ndocker commands use: default\n\
             Machine default: running, vz, docker, aarch64, 2 CPUs, 2.5 GB, Docker 27.3.1\n\
             Machine work: stopped, vz, docker, aarch64, 2 CPUs, 4 GB, Kubernetes\n"
        );
        assert!(!text.contains("/Users") && !text.contains("/home"));
        // Nothing found: Colima is said missing and there are no machines.
        assert_eq!(
            diagnostics_text("0.3.0", "linux x86_64", None, None, &[]),
            "Colima Desk 0.3.0\nlinux x86_64\nColima not found\nMachines: none\n"
        );
    }
}
