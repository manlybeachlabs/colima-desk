//! The app's settings. Counterpart of `DeskSettings` in `Sources/DeskKit/Domain/Operation.swift`. Every field has a default, so a
//! settings file from an older version loads (missing fields take their default, as in Swift).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// What Quit does when machines run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QuitMachines {
    #[default]
    Ask,
    Stop,
    KeepRunning,
}

fn yes() -> bool {
    true
}

fn five() -> f64 {
    5.0
}

fn twelve() -> f64 {
    12.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeskSettings {
    /// A colima executable the person chose; none to find it on PATH.
    pub colima_path: Option<String>,
    pub launch_at_login: bool,
    pub show_menu_bar_icon: bool,
    pub show_in_dock: bool,
    pub appearance: Appearance,
    /// The machine the app opens on; none for the first running one.
    pub default_machine: Option<String>,
    /// Seconds between polls of machine state.
    pub refresh_seconds: f64,
    pub confirm_deletes: bool,
    pub terminal_font_size: f64,
    pub first_run_done: bool,
    pub start_default_machine_on_open: bool,
    pub quit_with_machines_running: QuitMachines,
    /// The Connection Manager opens when the app starts (its checkbox, ia-S26, ia-S38).
    #[serde(default = "yes")]
    pub show_manager_on_start: bool,
    /// The connection opened last (`colima`, or a target id): the start opens it when the manager is not shown (ia-S38).
    pub last_connection: Option<String>,
    /// The local engines the person added as connections, by target id; the others are only suggested (ia-S32, ia-S33).
    pub added_engines: Vec<String>,
    /// The person closed Overview's card "Copy your containers, images and volumes from Docker Desktop to Colima" (ia-S57).
    pub migrate_card_dismissed: bool,
}

impl Default for DeskSettings {
    fn default() -> Self {
        Self {
            colima_path: None,
            launch_at_login: false,
            show_menu_bar_icon: yes(),
            show_in_dock: yes(),
            appearance: Appearance::System,
            default_machine: None,
            refresh_seconds: five(),
            confirm_deletes: yes(),
            terminal_font_size: twelve(),
            first_run_done: false,
            start_default_machine_on_open: yes(),
            quit_with_machines_running: QuitMachines::Ask,
            show_manager_on_start: yes(),
            last_connection: None,
            added_engines: vec![],
            migrate_card_dismissed: false,
        }
    }
}

/// General > Updates as the updater reports it (`Settings::updates`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatesInfo {
    /// This copy updates itself; when not, `reason` says why (a sentence without a trailing period).
    pub can_update: bool,
    pub reason: Option<String>,
    pub automatic_checks: bool,
    pub automatic_downloads: bool,
    /// Seconds since 1970 (UTC); none: never checked.
    pub last_checked: Option<i64>,
    /// The version that was found and is waiting, when there is one.
    pub available_version: Option<String>,
    /// The feed address in use; empty is the default feed.
    pub feed_url: String,
}

/// What one Check for Updates found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateCheck {
    UpToDate,
    /// A newer version exists.
    Available {
        version: String,
    },
    /// The check could not finish: one plain sentence, no codes.
    Failed(String),
}
