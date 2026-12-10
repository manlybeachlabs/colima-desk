// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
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
        }
    }
}
