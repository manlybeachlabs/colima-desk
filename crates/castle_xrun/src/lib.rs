// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! `castle_xrun`: runs a UI scenario against `colima_desk` by test id.
//!
//! A scenario is a JSON file in `Scripts/ui/rs-flows/` (`{"name", "tags", "env", "steps": [{"press": "sidebar.images"}, ...]}`; each step
//! has one key that names it). The runner starts the app with `COLIMA_DESK_TEST_IDS=<socket>` and asks it for the ids table.
//!
//! Two drivers press things:
//! * **xdo** (Linux): starts the app on its own Xvfb display and clicks and types there with `xdotool`: real input, never the
//!   person's display.
//! * **channel** (macOS, and anywhere without Xvfb): the app sends the same mouse and key events into its own window
//!   (`press <id>` on the socket): no real input, no screen.

pub mod client;
pub mod driver;
pub mod live;
pub mod run;
pub mod scenario;
