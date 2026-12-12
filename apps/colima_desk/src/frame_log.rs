// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `COLIMA_DESK_FRAME_LOG=<file>`: the main window redraws every frame and the time between frames is appended to the file, one
//! number (milliseconds) per line. It is how the glass write-up measures scrolling on a Mac: the window is driven by the display, so a
//! frame that is late shows as a long gap. Off unless the variable is set; a person's run never has it.

use gpui::Window;
use std::cell::RefCell;
use std::io::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Log {
    path: PathBuf,
    last: Option<Instant>,
    flushed: Instant,
    gaps: Vec<f32>,
}

/// Starts the log on this window when the variable asks for it.
pub fn start_from_env(window: &mut Window) {
    let Some(path) = std::env::var_os("COLIMA_DESK_FRAME_LOG").map(PathBuf::from) else {
        return;
    };
    let _ = std::fs::write(&path, "");
    let log = Rc::new(RefCell::new(Log {
        path,
        last: None,
        flushed: Instant::now(),
        gaps: Vec::new(),
    }));
    arm(window, log);
}

fn arm(window: &mut Window, log: Rc<RefCell<Log>>) {
    window.on_next_frame(move |window, _| {
        {
            let mut l = log.borrow_mut();
            let now = Instant::now();
            if let Some(last) = l.last {
                let gap = now.duration_since(last).as_secs_f32() * 1000.0;
                l.gaps.push(gap);
            }
            l.last = Some(now);
            if l.flushed.elapsed() > Duration::from_secs(1) {
                let text: String = l.gaps.drain(..).map(|g| format!("{g:.3}\n")).collect();
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&l.path) {
                    let _ = f.write_all(text.as_bytes());
                }
                l.flushed = Instant::now();
            }
        }
        // Draw again next frame: the log measures the draw cadence, not the idle app.
        window.refresh();
        arm(window, log.clone());
    });
}
