// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! File > Migrate from Docker Desktop… (the Rust twin of `Sources/FeatureMigrate`). The window's Shell owns one [`MigrateView`]: the sheet
//! with the choices, and the same sheet read-only on a copy's steps and result (the row's Details). The copy itself is a background job
//! (`desk_state::JobKind::Migrate`); its row sits under the toolbar and has Cancel, Details and, when it ended, Try Again and Dismiss.
//!
//! Test ids: `migrate` (the sheet), `migrate-finding`, `migrate-reading`, `migrate-not-installed`, `migrate-not-running`,
//! `migrate-no-machine`, `migrate-read-failed`, `migrate-nothing`, `migrate-machine`, `migrate-kind-<images|volumes|containers>`,
//! `migrate-skipped`, `migrate-warnings`, `migrate-untouched`, `migrate-copy`, `migrate-cancel`, `migrate-check-again`, and for a copy
//! `migrate-progress-title`, `migrate-step-<n>`, `migrate-current`, `migrate-result-title`, `migrate-result-line`, `migrate-failed`,
//! `migrate-failed-<n>`, `migrate-failed-<n>-details-toggle`, `migrate-not-copied`, `migrate-try-again`, `migrate-done`.

mod view;

pub use view::MigrateView;
