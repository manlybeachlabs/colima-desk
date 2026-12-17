// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the Software Update window shows for a status: the screen, its words, its buttons. Pure, so a test states every screen.

use super::{Problem, Release, Snapshot, Stage};

pub const TITLE_FOUND: &str = "A new version of Colima Desk is available!";
pub const NOTES_HEADING: &str = "Release Notes:";
pub const NO_NOTES: &str = "There are no release notes for this version.";
pub const AUTO_DOWNLOAD: &str = "Automatically download and install updates in the future";
pub const TITLE_CHECKING: &str = "Checking for updates…";
pub const TITLE_DOWNLOADING: &str = "Downloading update…";
pub const TITLE_READY: &str = "Ready to Install";
pub const TITLE_INSTALLING: &str = "Installing…";
pub const TITLE_UP_TO_DATE: &str = "You're up to date!";
pub const TITLE_OFF: &str = "Updates are off";
pub const ADMIN_NOTE: &str = "Your system will ask for your password to install it.";

/// Which screen of the one window is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Checking,
    Found {
        release: Release,
        current: String,
        auto_download: bool,
    },
    Downloading {
        release: Release,
        percent: u8,
    },
    Ready {
        release: Release,
        needs_admin: bool,
    },
    Installing {
        release: Release,
    },
    UpToDate {
        current: String,
    },
    Error(Problem),
    Off {
        reason: String,
    },
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Skip,
    Remind,
    Install,
    Cancel,
    InstallAndRelaunch,
    Later,
    Ok,
}

/// One button of the foot: its words, what it does, and the test id a flow presses it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Btn {
    pub act: Act,
    pub label: &'static str,
    pub id: &'static str,
    /// Filled, and answers Return.
    pub default: bool,
}

impl Screen {
    /// The screen of a status. `checking` is a manual check that has not answered yet; `problem` is what a call of this window failed
    /// with (the status of the updater, when it has an error of its own, says the same).
    pub fn of(snap: &Snapshot, checking: bool, problem: Option<&Problem>) -> Screen {
        if !snap.can_update {
            return Screen::Off {
                reason: snap
                    .reason
                    .clone()
                    .unwrap_or_else(|| "This copy of Colima Desk does not update itself".into()),
            };
        }
        let current = snap.current_version.clone();
        match &snap.stage {
            Stage::Available(release) => Screen::Found {
                release: release.clone(),
                current,
                auto_download: snap.automatic_downloads,
            },
            Stage::Downloading { release, percent } => Screen::Downloading {
                release: release.clone(),
                percent: *percent,
            },
            Stage::Ready(release) => Screen::Ready {
                release: release.clone(),
                needs_admin: snap.needs_admin,
            },
            Stage::Installing(release) => Screen::Installing {
                release: release.clone(),
            },
            // A check this window started has not answered: nothing the updater remembers from before counts yet.
            _ if checking => Screen::Checking,
            _ if problem.is_some() => Screen::Error(problem.unwrap().clone()),
            Stage::Failed(p) => Screen::Error(p.clone()),
            Stage::Checking => Screen::Checking,
            Stage::UpToDate | Stage::Idle => Screen::UpToDate { current },
        }
    }

    /// The buttons at the foot, left to right; the first of `leading` stands at the left edge apart from the others.
    pub fn buttons(&self) -> Vec<Btn> {
        let b = |act, label, id, default| Btn {
            act,
            label,
            id,
            default,
        };
        match self {
            Screen::Found { .. } => vec![
                b(Act::Skip, "Skip This Version", "update.skip", false),
                b(Act::Remind, "Remind Me Later", "update.remind", false),
                b(Act::Install, "Install Update", "update.install", true),
            ],
            Screen::Downloading { .. } | Screen::Checking => {
                vec![b(Act::Cancel, "Cancel", "update.cancel", false)]
            }
            Screen::Ready { .. } => vec![
                b(Act::Later, "Later", "update.later", false),
                b(
                    Act::InstallAndRelaunch,
                    "Install and Relaunch",
                    "update.install-relaunch",
                    true,
                ),
            ],
            Screen::Installing { .. } => vec![],
            Screen::UpToDate { .. } | Screen::Error(_) | Screen::Off { .. } => {
                vec![b(Act::Ok, "OK", "update.ok", true)]
            }
        }
    }

    /// What Return does.
    pub fn default_act(&self) -> Option<Act> {
        self.buttons().iter().find(|b| b.default).map(|b| b.act)
    }

    /// What Esc (and the window's close button) does: the answer that asks for nothing.
    pub fn dismiss_act(&self) -> Option<Act> {
        match self {
            Screen::Found { .. } => Some(Act::Remind),
            Screen::Ready { .. } => Some(Act::Later),
            Screen::Checking | Screen::Downloading { .. } => Some(Act::Cancel),
            Screen::UpToDate { .. } | Screen::Error(_) | Screen::Off { .. } => Some(Act::Ok),
            Screen::Installing { .. } => None,
        }
    }

    /// The test id of the screen (`update.screen.found`), so a flow knows which one it is looking at.
    pub fn id(&self) -> &'static str {
        match self {
            Screen::Checking => "update.screen.checking",
            Screen::Found { .. } => "update.screen.found",
            Screen::Downloading { .. } => "update.screen.downloading",
            Screen::Ready { .. } => "update.screen.ready",
            Screen::Installing { .. } => "update.screen.installing",
            Screen::UpToDate { .. } => "update.screen.up-to-date",
            Screen::Error(_) => "update.screen.error",
            Screen::Off { .. } => "update.screen.off",
        }
    }

    /// The bold line.
    pub fn title(&self) -> String {
        match self {
            Screen::Checking => TITLE_CHECKING.into(),
            Screen::Found { .. } => TITLE_FOUND.into(),
            Screen::Downloading { .. } => TITLE_DOWNLOADING.into(),
            Screen::Ready { .. } => TITLE_READY.into(),
            Screen::Installing { .. } => TITLE_INSTALLING.into(),
            Screen::UpToDate { .. } => TITLE_UP_TO_DATE.into(),
            Screen::Error(p) => p.message.clone(),
            Screen::Off { .. } => TITLE_OFF.into(),
        }
    }

    /// The line under it (none while checking).
    pub fn message(&self) -> Option<String> {
        match self {
            Screen::Checking => None,
            Screen::Found {
                release, current, ..
            } => Some(found_message(&release.version, current)),
            Screen::Downloading { release, percent } => Some(size_words(*percent, release.size)),
            Screen::Ready {
                release,
                needs_admin,
            } => Some(ready_message(&release.version, *needs_admin)),
            Screen::Installing { release } => {
                Some(format!("Colima Desk will reopen as {}", release.version))
            }
            Screen::UpToDate { current } => Some(format!(
                "Colima Desk {current} is currently the newest version available."
            )),
            Screen::Error(p) => p.hint.clone(),
            Screen::Off { reason } => Some(format!("{}.", reason.trim_end_matches('.'))),
        }
    }
}

pub fn found_message(version: &str, current: &str) -> String {
    format!(
        "Colima Desk {version} is now available—you have {current}. Would you like to download it now?"
    )
}

pub fn ready_message(version: &str, needs_admin: bool) -> String {
    let base = format!("Colima Desk will quit and reopen as {version}");
    if needs_admin {
        format!("{base}. {ADMIN_NOTE}")
    } else {
        base
    }
}

/// "4.2 MB" (a megabyte is a million bytes, as the Mac and GNOME say it); a package under 100 kB is in kB.
pub fn megabytes(bytes: u64) -> String {
    if bytes < 100_000 {
        format!("{:.0} kB", bytes as f64 / 1_000.0)
    } else if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

/// "4.2 MB of 18.9 MB".
pub fn size_words(percent: u8, total: u64) -> String {
    if total == 0 {
        return format!("{percent}%");
    }
    let done = total * u64::from(percent.min(100)) / 100;
    // Both numbers share one unit (a download of 900 MB reads "420 MB of 900 MB", not "0.4 GB of 900 MB").
    if total >= 1_000_000_000 {
        format!(
            "{:.1} GB of {:.1} GB",
            done as f64 / 1e9,
            total as f64 / 1e9
        )
    } else {
        format!("{} of {}", megabytes(done), megabytes(total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release {
            version: "0.3.2".into(),
            notes_markdown: "- x".into(),
            notes_html: String::new(),
            size: 18_900_000,
        }
    }

    fn snap(stage: Stage) -> Snapshot {
        Snapshot {
            can_update: true,
            reason: None,
            current_version: "0.3.1".into(),
            automatic_downloads: false,
            quiet: false,
            needs_admin: false,
            stage,
        }
    }

    fn problem() -> Problem {
        Problem {
            message: "Could not reach the update server".into(),
            hint: Some("Check your connection and try again".into()),
        }
    }

    #[test]
    fn case_updr_28_every_status_has_its_screen() {
        let r = release();
        let screen = |stage, checking, p: Option<&Problem>| Screen::of(&snap(stage), checking, p);
        assert!(matches!(
            screen(Stage::Available(r.clone()), false, None),
            Screen::Found { .. }
        ));
        assert!(matches!(
            screen(
                Stage::Downloading {
                    release: r.clone(),
                    percent: 22
                },
                false,
                None
            ),
            Screen::Downloading { percent: 22, .. }
        ));
        assert!(matches!(
            screen(Stage::Ready(r.clone()), false, None),
            Screen::Ready { .. }
        ));
        assert!(matches!(
            screen(Stage::Installing(r.clone()), false, None),
            Screen::Installing { .. }
        ));
        assert!(matches!(
            screen(Stage::UpToDate, false, None),
            Screen::UpToDate { .. }
        ));
        assert!(matches!(
            screen(Stage::Failed(problem()), false, None),
            Screen::Error(_)
        ));
        assert!(matches!(
            screen(Stage::Checking, false, None),
            Screen::Checking
        ));
        // a manual check that has not answered hides what the updater remembers from before (an old failure, "up to date")
        assert!(matches!(
            screen(Stage::Failed(problem()), true, None),
            Screen::Checking
        ));
        assert!(matches!(
            screen(Stage::UpToDate, true, None),
            Screen::Checking
        ));
        // but never an update that was found or is on its way
        assert!(matches!(
            screen(Stage::Available(r.clone()), true, None),
            Screen::Found { .. }
        ));
        // a call that failed with no state of its own (nothing ready to install)
        assert!(matches!(
            screen(Stage::Idle, false, Some(&problem())),
            Screen::Error(_)
        ));
        // a copy that cannot update says why, whatever else
        let mut off = snap(Stage::Idle);
        off.can_update = false;
        off.reason = Some("This copy of Colima Desk does not update itself".into());
        let s = Screen::of(&off, true, None);
        assert_eq!(
            s,
            Screen::Off {
                reason: "This copy of Colima Desk does not update itself".into()
            }
        );
        assert_eq!(
            s.message().as_deref(),
            Some("This copy of Colima Desk does not update itself.")
        );
    }

    #[test]
    fn case_updr_28_the_words_of_the_brief() {
        let found = Screen::of(&snap(Stage::Available(release())), false, None);
        assert_eq!(found.title(), "A new version of Colima Desk is available!");
        assert_eq!(
            found.message().unwrap(),
            "Colima Desk 0.3.2 is now available—you have 0.3.1. Would you like to download it now?"
        );
        let labels = |s: &Screen| -> Vec<&str> { s.buttons().iter().map(|b| b.label).collect() };
        assert_eq!(
            labels(&found),
            ["Skip This Version", "Remind Me Later", "Install Update"]
        );
        assert_eq!(found.default_act(), Some(Act::Install));
        assert_eq!(found.dismiss_act(), Some(Act::Remind));
        let ready = Screen::of(&snap(Stage::Ready(release())), false, None);
        assert_eq!(ready.title(), "Ready to Install");
        assert_eq!(
            ready.message().unwrap(),
            "Colima Desk will quit and reopen as 0.3.2"
        );
        assert_eq!(labels(&ready), ["Later", "Install and Relaunch"]);
        assert_eq!(ready.default_act(), Some(Act::InstallAndRelaunch));
        let mut admin = snap(Stage::Ready(release()));
        admin.needs_admin = true;
        assert!(Screen::of(&admin, false, None)
            .message()
            .unwrap()
            .ends_with("ask for your password to install it."));
        let dl = Screen::of(
            &snap(Stage::Downloading {
                release: release(),
                percent: 22,
            }),
            false,
            None,
        );
        assert_eq!(dl.title(), "Downloading update…");
        assert_eq!(dl.message().unwrap(), "4.2 MB of 18.9 MB");
        assert_eq!(labels(&dl), ["Cancel"]);
        let up = Screen::of(&snap(Stage::UpToDate), false, None);
        assert_eq!(up.title(), "You're up to date!");
        assert_eq!(
            up.message().unwrap(),
            "Colima Desk 0.3.1 is currently the newest version available."
        );
        assert_eq!((labels(&up), up.default_act()), (vec!["OK"], Some(Act::Ok)));
        let err = Screen::of(&snap(Stage::Failed(problem())), false, None);
        assert_eq!(err.title(), "Could not reach the update server");
        assert_eq!(
            err.message().unwrap(),
            "Check your connection and try again"
        );
        let inst = Screen::of(&snap(Stage::Installing(release())), false, None);
        assert_eq!(inst.title(), "Installing…");
        assert!(inst.buttons().is_empty() && inst.dismiss_act().is_none());
    }

    #[test]
    fn case_updr_28_sizes_read_as_the_mac_says_them() {
        assert_eq!(megabytes(4_200_000), "4.2 MB");
        assert_eq!(megabytes(50_000), "50 kB");
        assert_eq!(size_words(0, 18_900_000), "0 kB of 18.9 MB");
        assert_eq!(size_words(100, 18_900_000), "18.9 MB of 18.9 MB");
        assert_eq!(size_words(50, 1_200_000_000), "0.6 GB of 1.2 GB");
        assert_eq!(size_words(37, 0), "37%");
        // every screen has its own id, and each id is unique
        let r = release();
        let ids: Vec<&str> = [
            Screen::Checking,
            Screen::Found {
                release: r.clone(),
                current: "1".into(),
                auto_download: false,
            },
            Screen::Downloading {
                release: r.clone(),
                percent: 1,
            },
            Screen::Ready {
                release: r.clone(),
                needs_admin: false,
            },
            Screen::Installing { release: r },
            Screen::UpToDate {
                current: "1".into(),
            },
            Screen::Error(problem()),
            Screen::Off { reason: "x".into() },
        ]
        .iter()
        .map(Screen::id)
        .collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }
}
