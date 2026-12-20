//! Unlock policy (docs/decisions/0002-unlock-policy.md): when the open vault
//! is locked again. A background thread checks the rules every few seconds.
//!
//! Locking when Windows locks is reported by `session`. After a lock,
//! presets with quick unlock let Windows Hello reopen the vault with the
//! master password kept (encrypted) in memory, until the password age runs
//! out.

use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::platform::session;
use crate::state::AppState;

const MINUTE: Duration = Duration::from_secs(60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How often the watcher thread checks the rules.
const TICK: Duration = Duration::from_secs(5);

/// How often expired items are checked for automatic deletion while the
/// vault stays unlocked; it also runs on the first tick after each unlock.
const CLEANUP_EVERY: Duration = Duration::from_secs(60 * 60);

/// How long tuck waits after the last use before saving the uses recorded
/// since the last save: several copies in a row cost one save.
const SAVE_USAGE_AFTER: Duration = Duration::from_secs(30);
/// A tick that arrives this much later than expected means the machine was
/// asleep or hibernating: the thread's timer does not run then, but the wall
/// clock moves on. Moving the clock forward by hand also triggers it, which
/// errs on the safe side.
const SLEEP_GAP: Duration = Duration::from_secs(30);

/// Event sent to every window when the vault locks.
pub const LOCKED_EVENT: &str = "vault-locked";

/// The unlock preset chosen in config.json.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Convenient,
    #[default]
    Balanced,
    Strict,
}

/// The rules a preset stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Lock when Windows locks or the machine sleeps.
    pub lock_with_windows: bool,
    /// Lock after this long without using tuck.
    pub idle_lock: Option<Duration>,
    /// The master password must be typed again after this long, even if the
    /// vault has been in use the whole time.
    pub password_max_age: Duration,
    /// After a lock, Windows Hello can unlock instead of the master password.
    pub quick_unlock: bool,
}

impl Preset {
    /// The rules of this preset (ADR 0002).
    pub fn policy(self) -> Policy {
        match self {
            Self::Convenient => Policy {
                lock_with_windows: false,
                idle_lock: None,
                password_max_age: 30 * DAY,
                quick_unlock: true,
            },
            Self::Balanced => Policy {
                lock_with_windows: true,
                idle_lock: None,
                password_max_age: 14 * DAY,
                quick_unlock: true,
            },
            // "Every unlock" asks for the password, and the idle lock makes
            // sure unlocks are not far apart; the age limit then never fires
            // before the idle lock does.
            Self::Strict => Policy {
                lock_with_windows: true,
                idle_lock: Some(10 * MINUTE),
                password_max_age: DAY,
                quick_unlock: false,
            },
        }
    }
}

/// When the master password was last typed and the vault last used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    /// A Windows Hello unlock keeps the time of the password unlock it
    /// stands in for, so the password age keeps counting.
    pub password_entered_at: SystemTime,
    /// The last command that used the vault, for the idle lock.
    pub last_used: SystemTime,
}

impl Activity {
    /// A vault opened at `now` with a password typed at `password_entered_at`.
    pub fn new(password_entered_at: SystemTime, now: SystemTime) -> Self {
        Self {
            password_entered_at,
            last_used: now,
        }
    }
}

/// Why the vault locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The lock button or the tray menu.
    Manual,
    Sleep,
    WindowsLock,
    Idle,
    PasswordAge,
}

/// Decides whether the vault must lock now. `slept` says whether the machine
/// was asleep since the last check.
pub fn check(policy: Policy, activity: Activity, now: SystemTime, slept: bool) -> Option<Reason> {
    // A clock set backwards gives an error here; treat it as no time passed.
    let since = |time: SystemTime| now.duration_since(time).unwrap_or_default();

    if slept && policy.lock_with_windows {
        Some(Reason::Sleep)
    } else if policy
        .idle_lock
        .is_some_and(|limit| since(activity.last_used) >= limit)
    {
        Some(Reason::Idle)
    } else if since(activity.password_entered_at) >= policy.password_max_age {
        Some(Reason::PasswordAge)
    } else {
        None
    }
}

/// Locks the vault now and tells every window, which drop what they show.
pub fn lock_now(app: &AppHandle, reason: Reason) {
    app.state::<AppState>().lock_vault();
    crate::log::info(&format!("locked: {reason:?}"));
    let _ = app.emit(LOCKED_EVENT, reason);
}

/// Starts applying the unlock preset: the watcher thread, and locking when
/// Windows locks. Both read the preset in use each time, so a preset changed
/// in the settings applies at once, without a restart.
pub fn start(app: &AppHandle) {
    start_watcher(app.clone());
    let on_lock = app.clone();
    // Not fatal: the vault still locks after sleep, when idle and by hand.
    // But the presets promise it, so the user is told, not just the log.
    if let Err(error) = session::on_session_lock(move || {
        if on_lock.state::<AppState>().policy().lock_with_windows {
            lock_now(&on_lock, Reason::WindowsLock);
        }
    }) {
        app.state::<AppState>().warn(format!(
            "tuck cannot lock when Windows locks ({error:#}); it still locks after sleep and by hand"
        ));
    }
}

/// Starts the thread that locks the vault when the policy says so.
fn start_watcher(app: AppHandle) {
    thread::spawn(move || {
        let mut last_tick = SystemTime::now();
        // The unlock (by its lock epoch) and time of the last cleanup.
        let mut last_cleanup: Option<(u64, SystemTime)> = None;
        loop {
            thread::sleep(TICK);
            let now = SystemTime::now();
            let late = now.duration_since(last_tick).unwrap_or_default();
            let slept = late >= TICK + SLEEP_GAP;
            last_tick = now;

            let state = app.state::<AppState>();
            let policy = state.policy();
            state.expire_quick_unlock(now, policy.password_max_age);
            let Some(activity) = state.activity() else {
                continue;
            };
            if let Some(reason) = check(policy, activity, now, slept) {
                lock_now(&app, reason);
            } else {
                let epoch = state.lock_epoch();
                if cleanup_due(last_cleanup, epoch, now) {
                    last_cleanup = Some((epoch, now));
                    if state.delete_expired(now) > 0 {
                        crate::commands::notify_changed(&app);
                    }
                }
                // Once per quiet spell, so a file held by sync is not retried
                // (and logged) every tick; locking and quitting try again.
                let idle = now.duration_since(activity.last_used).unwrap_or_default();
                if idle >= SAVE_USAGE_AFTER && idle < SAVE_USAGE_AFTER + TICK {
                    state.save_usage();
                }
            }
        }
    });
}

/// Whether expired items should be checked now: first after each unlock,
/// then every [`CLEANUP_EVERY`]. A clock set backwards counts as due.
fn cleanup_due(last: Option<(u64, SystemTime)>, epoch: u64, now: SystemTime) -> bool {
    match last {
        Some((last_epoch, at)) if last_epoch == epoch => now
            .duration_since(at)
            .map_or(true, |since| since >= CLEANUP_EVERY),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_runs_after_each_unlock_and_then_hourly() {
        let start = at(1_000);
        assert!(cleanup_due(None, 1, start));
        let last = Some((1, start));
        assert!(!cleanup_due(last, 1, start + TICK));
        assert!(!cleanup_due(last, 1, start + CLEANUP_EVERY - TICK));
        assert!(cleanup_due(last, 1, start + CLEANUP_EVERY));
        // Locked and unlocked again: the epoch changed.
        assert!(cleanup_due(last, 2, start + TICK));
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds)
    }

    fn unlocked_at_zero() -> Activity {
        Activity::new(at(0), at(0))
    }

    #[test]
    fn sleep_locks_balanced_and_strict_but_not_convenient() {
        let activity = unlocked_at_zero();
        let now = at(60);
        assert_eq!(
            check(Preset::Balanced.policy(), activity, now, true),
            Some(Reason::Sleep)
        );
        assert_eq!(
            check(Preset::Strict.policy(), activity, now, true),
            Some(Reason::Sleep)
        );
        assert_eq!(
            check(Preset::Convenient.policy(), activity, now, true),
            None
        );
    }

    #[test]
    fn only_strict_locks_when_idle() {
        let activity = unlocked_at_zero();
        let later = at(10 * 60);
        assert_eq!(
            check(Preset::Strict.policy(), activity, later, false),
            Some(Reason::Idle)
        );
        assert_eq!(
            check(Preset::Balanced.policy(), activity, later, false),
            None
        );

        let used_recently = Activity {
            last_used: at(9 * 60),
            ..activity
        };
        assert_eq!(
            check(Preset::Strict.policy(), used_recently, later, false),
            None
        );
    }

    #[test]
    fn the_password_is_asked_again_after_the_maximum_age() {
        let in_use = |day: u64| Activity {
            password_entered_at: at(0),
            last_used: at(day * 86_400),
        };
        let balanced = Preset::Balanced.policy();
        assert_eq!(check(balanced, in_use(13), at(13 * 86_400), false), None);
        assert_eq!(
            check(balanced, in_use(14), at(14 * 86_400), false),
            Some(Reason::PasswordAge)
        );
        let convenient = Preset::Convenient.policy();
        assert_eq!(check(convenient, in_use(29), at(29 * 86_400), false), None);
        assert_eq!(
            check(convenient, in_use(30), at(30 * 86_400), false),
            Some(Reason::PasswordAge)
        );
    }

    #[test]
    fn a_clock_set_backwards_does_not_lock() {
        let activity = Activity::new(at(1_000), at(1_000));
        assert_eq!(check(Preset::Strict.policy(), activity, at(0), false), None);
    }

    #[test]
    fn presets_read_from_config_in_lowercase() {
        let preset: Preset = serde_json::from_str("\"strict\"").unwrap();
        assert_eq!(preset, Preset::Strict);
        assert_eq!(Preset::default(), Preset::Balanced);
    }
}
