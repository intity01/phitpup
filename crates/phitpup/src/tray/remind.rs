//! Balloons: the update reminder, the ask for a review, and problems in the settings.

use super::*;

/// Whether the update reminder should show: this build is old enough, and
/// it has not shown recently. Times in Unix seconds.
pub(super) fn reminder_due(built: u64, now: u64, last: Option<u64>) -> bool {
    built > 0
        && now.saturating_sub(built) >= REMIND_AFTER
        && last.is_none_or(|t| now.saturating_sub(t) >= REMIND_EVERY)
}

/// Shows the update reminder if it is due. PhitPup cannot know whether a
/// new version is out (it has no networking code; checking is up to the
/// person, on the About page), only how old it is.
pub(super) fn remind_if_due() {
    let on = APP
        .get()
        .is_some_and(|a| a.config.lock().unwrap().remind_updates);
    let built: u64 = env!("PHITPUP_BUILT").parse().unwrap_or(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if !on || crate::store::packaged() || !reminder_due(built, now, settings::last_reminder()) {
        return;
    }
    settings::set_last_reminder(now);
    let months = now.saturating_sub(built) / (30 * DAY);
    balloon(
        t("A newer PhitPup may be out"),
        &t("You have version {v}, from about {months} months ago. Click here to open the download page.")
            .replace("{v}", env!("CARGO_PKG_VERSION"))
            .replace("{months}", &months.to_string()),
    );
    BALLOON_LINK.set(Some(settings::RELEASES.into()));
}

/// Whether to ask for a review: the Store build, which has fixed enough
/// words, has been running a while, and has never asked. It asks once;
/// "Rate PhitPup" on the About page stays for later.
pub(super) fn review_due(packaged: bool, fixed: u64, uptime: u64, asked: Option<u64>) -> bool {
    packaged && fixed >= REVIEW_AFTER && uptime >= REVIEW_UPTIME && asked.is_none()
}

/// Asks for a Store review if it is due, at most once a run.
pub(super) fn ask_review_if_due() {
    static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let uptime = STARTED
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs();
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let packaged = crate::store::packaged();
    if !packaged || settings::review_asked().is_some() {
        DONE.store(true, Ordering::Relaxed);
        return;
    }
    let fixed = settings::words_fixed();
    if !review_due(packaged, fixed, uptime, None) || window::is_open() {
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    settings::set_review_asked(now);
    balloon(
        t("Is PhitPup helping?"),
        &t("It has fixed {n} words for you so far. Click here to rate it in the Microsoft Store; a few words help others find it.")
            .replace("{n}", &crate::window::group_digits(fixed)),
    );
    BALLOON_LINK.set(Some(crate::store::REVIEW.into()));
}

pub(super) fn balloon(title: &str, text: &str) {
    BALLOON_LINK.set(None);
    BALLOON_REPORT.set(false);
    let mut nid = notify_data();
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO;
    copy(&mut nid.szInfoTitle, title);
    copy(&mut nid.szInfo, text);
    // SAFETY: nid is fully initialised.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

pub(super) fn warn_settings(problems: &[String]) {
    let text = t("Some lines in the settings file could not be read, so their defaults are used:\n{problems}\n\n{file}")
        .replace("{problems}", &problems.join("\n"))
        .replace("{file}", &settings::path().display().to_string());
    // SAFETY: NUL-terminated strings; blocks only this thread.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(&text).as_ptr(),
            wide("PhitPup").as_ptr(),
            MB_OK | MB_ICONWARNING,
        )
    };
}
