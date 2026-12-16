//! The words of updates, in one place (the app menu, the menu bar, Settings, the About page). Same words as the Swift app's
//! `UpdatesWords`, plus the ones the new states and the channel need.

use chrono::{Datelike, NaiveDateTime};

pub const CHECK_FOR_UPDATES: &str = "Check for Updates…";
pub const INSTALL_UPDATE: &str = "Install Update";
pub const CANNOT_UPDATE: &str = "This copy of Colima Desk does not update itself";
pub const CANNOT_UPDATE_PACKAGE_MANAGER: &str =
    "This copy of Colima Desk was installed with your package manager; update it there";
pub const NO_KEY: &str =
    "This version does not update itself yet: new versions are on github.com/manlybeachlabs/colima-desk/releases";
pub const TEST_COPY: &str = "This test copy does not update itself";
pub const UPDATES_ARE_OFF: &str = "Updates are off";
pub const AUTOMATIC_CHECKS: &str = "Check for updates automatically";
pub const AUTOMATIC_CHECKS_HELP: &str = "Once a day";
pub const AUTOMATIC_DOWNLOADS: &str = "Download updates automatically";
pub const AUTOMATIC_DOWNLOADS_HELP: &str = "Installed when Colima Desk quits";
pub const CHANNEL: &str = "Update channel";
pub const FEED_ADDRESS: &str = "Feed address";
pub const NEVER: &str = "Never";
pub const UP_TO_DATE: &str = "Colima Desk is up to date";

/// "Colima Desk 0.3.1 is available".
pub fn available(version: &str) -> String {
    format!("Colima Desk {version} is available")
}

/// "Colima Desk 0.3.0" for Settings' version line.
pub fn version_line(version: &str) -> String {
    format!("Colima Desk {version}")
}

/// "Last checked: Today at 09:12". `last` and `now` are local times.
pub fn last_checked(last: Option<NaiveDateTime>, now: NaiveDateTime) -> String {
    let Some(last) = last else {
        return NEVER.to_string();
    };
    let time = last.format("%H:%M");
    if last.date() == now.date() {
        return format!("Today at {time}");
    }
    if now.date().pred_opt() == Some(last.date()) {
        return format!("Yesterday at {time}");
    }
    let year = if last.year() == now.year() {
        String::new()
    } else {
        format!(" {}", last.year())
    };
    format!("{} {}{year}, {time}", last.format("%b"), last.day())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, 0)
            .unwrap()
    }

    #[test]
    fn case_updr_02_last_checked_words() {
        let now = at(2026, 12, 10, 13, 5);
        assert_eq!(last_checked(None, now), "Never");
        assert_eq!(
            last_checked(Some(at(2026, 12, 10, 9, 12)), now),
            "Today at 09:12"
        );
        assert_eq!(
            last_checked(Some(at(2026, 12, 9, 23, 59)), now),
            "Yesterday at 23:59"
        );
        assert_eq!(
            last_checked(Some(at(2026, 12, 3, 8, 0)), now),
            "Dec 3, 08:00"
        );
        assert_eq!(
            last_checked(Some(at(2025, 12, 31, 8, 0)), now),
            "Dec 31 2025, 08:00"
        );
        // yesterday across a month end
        assert_eq!(
            last_checked(Some(at(2026, 11, 30, 7, 30)), at(2026, 12, 1, 0, 10)),
            "Yesterday at 07:30"
        );
        assert_eq!(available("0.3.1"), "Colima Desk 0.3.1 is available");
        assert_eq!(version_line("0.3.0"), "Colima Desk 0.3.0");
        for sentence in [
            CANNOT_UPDATE,
            CANNOT_UPDATE_PACKAGE_MANAGER,
            NO_KEY,
            TEST_COPY,
        ] {
            assert!(!sentence.ends_with('.'));
        }
    }
}
