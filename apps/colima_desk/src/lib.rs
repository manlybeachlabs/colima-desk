// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `colima_desk` as a library: the composition root and what it wires, so the tests of the app can reach every part. The binary
//! (`src/main.rs`) only reads the flags and calls [`root::run`].
//!
//! * [`root`] chooses the engines and opens the window; [`app`] keeps the windows;
//! * [`live`] makes the live clients of `desk_model::DeskClients` over this computer; [`env`] says where everything is;
//! * [`menus`] is the Mac's menu bar;
//! * [`tray_host`], [`alerts`] and [`watch`], [`updates`], [`single`] and [`state`] are the parts that live outside the window.

pub mod alerts;
pub mod app;
pub mod args;
pub mod env;
pub mod frame_log;
pub mod glass;
pub mod ids_socket;
pub mod live;
pub mod menus;
pub mod root;
pub mod single;
pub mod state;
pub mod symbols;
pub mod system_look;
pub mod tray_host;
pub mod update_selftest;
pub mod updates;
pub mod watch;
