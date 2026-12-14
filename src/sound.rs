//! Alert sounds, using the built-in macOS system sounds via `afplay`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::theme::Level;

static MUTED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// Several alerts arriving together make one sound.
const GAP: Duration = Duration::from_secs(3);

pub fn muted() -> bool {
    MUTED.load(Ordering::Relaxed)
}

pub fn set_muted(m: bool) {
    MUTED.store(m, Ordering::Relaxed);
}

/// Play the sound for an alert of this level. Never blocks the UI.
pub fn alert(level: Level) {
    if cfg!(test) || muted() || level < Level::Warning {
        return;
    }
    {
        let mut last = LAST.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < GAP) {
            return;
        }
        *last = Some(Instant::now());
    }
    play(if level >= Level::Serious { "Sosumi" } else { "Glass" });
}

/// Short sound to confirm that sounds are on.
pub fn preview() {
    if !cfg!(test) {
        play("Glass");
    }
}

fn play(name: &str) {
    let path = format!("/System/Library/Sounds/{name}.aiff");
    std::thread::spawn(move || {
        let _ = std::process::Command::new("/usr/bin/afplay").arg(path).status();
    });
}
