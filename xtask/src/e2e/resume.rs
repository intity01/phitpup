//! `cargo xtask e2e resume`: PhitPup gets its keyboard hook back.
//!
//! Case 1 removes PhitPup's keyboard hook the way Windows can, without a
//! word: on F23 the test build (`PHITPUP_E2E_DROP_HOOK`) unhooks it and
//! keeps the stale handle. (A hook that only sleeps past
//! `LowLevelHooksTimeout` is skipped for those keys but not removed on
//! Windows 11 26100, so a stall cannot stand in for a removal.) No resume or
//! unlock signal is sent. The next keys must make
//! PhitPup notice and hook again within 2 seconds, and a wrong-layout word
//! typed then must be fixed. With `PHITPUP_E2E_NO_REARM=1` PhitPup does not
//! hook again, and this case must fail with "not re-armed".
//!
//! Case 2 takes the tray icon away, sends the resume and unlock messages
//! Windows sends after sleep and the lock screen, and checks that the icon
//! comes back and words are fixed.
//!
//! Both count the keyboard hook's calls per key press, so a second hook
//! (every key seen twice) fails the test.

use super::*;
use windows_sys::Win32::UI::Shell::{
    NIM_DELETE, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

/// The key on which the test build removes its hook. F24 is taken by `front`.
const DROP_KEY: u16 = 0x86; // VK_F23
/// The key pressed to count hook calls; it does nothing in Notepad.
const COUNT_KEY: u16 = 0x85; // VK_F22
/// `power.rs`: its hidden window, and the message that answers the number
/// of keyboard hook calls (only in test builds).
const POWER_CLASS: &str = "PhitPupPower";
const WM_HOOK_CALLS: u32 = 0x8000 + 20;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_UNLOCK: usize = 0x8;
/// What PhitPup logs when it hooks again.
const REARMED: &str = "re-armed";

impl Run {
    /// The resume cases; the number that failed.
    pub(super) fn resume_cases(&mut self) -> i32 {
        let cases: [(&str, Case); 2] = [
            (
                "Windows removes the hook; PhitPup hooks again with no signal",
                |r| {
                    r.fresh()?;
                    r.one_hook()?;
                    let from = log_len(&r.log);
                    tap(DROP_KEY, &[]);
                    pause(1000);
                    if !log_since(&r.log, from).contains("removed the keyboard hook") {
                        return Err("the test build did not remove its hook".into());
                    }
                    // The first keys after the removal: Windows sees them,
                    // PhitPup's removed hook does not. (F23's key-up may
                    // already have been such a key.)
                    let first_key = Instant::now();
                    r.fresh()?;
                    let rearmed =
                        wait_until("PhitPup to hook again", Duration::from_secs(2), || {
                            log_since(&r.log, from).contains(REARMED)
                        });
                    if rearmed.is_err() {
                        return Err(format!(
                            "not re-armed: {:.1} s after the first key the hook was still gone",
                            first_key.elapsed().as_secs_f32()
                        ));
                    }
                    // PhitPup's own time: hooking again, then fixing after
                    // Tab. The test's typing between them is not counted.
                    let hooked = first_key.elapsed();
                    let fixed = r.fixes_a_word()?;
                    let total = (hooked + fixed).as_secs_f32();
                    println!(
                        "        hooked again {:.1} s after the first key, fixed {:.1} s after Tab",
                        hooked.as_secs_f32(),
                        fixed.as_secs_f32()
                    );
                    if total > 2.0 {
                        return Err(format!(
                            "fixed {total:.1} s after the hook was lost, over 2 s"
                        ));
                    }
                    r.one_hook()
                },
            ),
            (
                "A resume, then an unlock, each bring back the hook and the tray icon",
                |r| {
                    let power = find(POWER_CLASS);
                    if power.is_null() {
                        return Err("PhitPup's power window is missing".into());
                    }
                    let tray = find(TRAY_CLASS);
                    if !icon_present(tray) {
                        return Err("the tray icon was missing before the test".into());
                    }
                    // One re-hook per 2 s: let the last case's settle.
                    pause(2100);
                    for (msg, wparam, why) in [
                        (
                            WM_POWERBROADCAST,
                            PBT_APMRESUMEAUTOMATIC,
                            "resumed from sleep",
                        ),
                        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK, "unlocked"),
                    ] {
                        remove_icon(tray);
                        if icon_present(tray) {
                            return Err("could not take the tray icon away to test it".into());
                        }
                        r.fresh()?;
                        let from = log_len(&r.log);
                        let want = format!("{REARMED}: {why}");
                        // SAFETY: posting a plain message to PhitPup's own window.
                        unsafe { PostMessageW(power, msg, wparam, 0) };
                        wait_until("the hook and icon back", Duration::from_secs(2), || {
                            log_since(&r.log, from).contains(&want) && icon_present(tray)
                        })
                        .map_err(|_| {
                            format!(
                                "not re-armed after \"{why}\": hooked again {}, tray icon {}",
                                log_since(&r.log, from).contains(&want),
                                if icon_present(tray) {
                                    "back"
                                } else {
                                    "missing"
                                }
                            )
                        })?;
                        pause(2100);
                    }
                    r.fixes_a_word()?;
                    r.one_hook()
                },
            ),
        ];
        let mut failed = 0;
        for (i, (name, case)) in cases.into_iter().enumerate() {
            if self.stopped {
                failed += 1;
                println!("  skip  {name}");
                continue;
            }
            match case(self) {
                Ok(()) => println!("  ok    {name}"),
                Err(why) => {
                    failed += 1;
                    let shot = self.dir.join(format!("fail-resume-{}.bmp", i + 1));
                    screenshot(&shot);
                    println!(
                        "  FAIL  {name}: {why}\n        screenshot {}",
                        shot.display()
                    );
                }
            }
        }
        println!(
            "{} of 2 passed; PhitPup's log: {}",
            2 - failed,
            self.log.display()
        );
        failed
    }

    /// A wrong-layout word is fixed within 2 s of the Tab that accepts it;
    /// how long PhitPup took (Tab to its "accepted" line; the test's own
    /// pauses and reading the text back are not counted).
    fn fixes_a_word(&mut self) -> Result<Duration, String> {
        self.fresh()?;
        type_text(SLIP);
        pause(500);
        let from = log_len(&self.log);
        tap(VK_TAB, &[]);
        let tab = Instant::now();
        wait_until("PhitPup to fix the word", Duration::from_secs(2), || {
            log_since(&self.log, from).contains("accepted:")
        })
        .map_err(|_| "not fixed within 2 s of Tab".to_string())?;
        let took = tab.elapsed();
        pause(400); // the keys PhitPup typed
        self.expect(HELLO)?;
        Ok(took)
    }

    /// Each key reaches exactly one PhitPup keyboard hook.
    fn one_hook(&mut self) -> Result<(), String> {
        let power = find(POWER_CLASS);
        if power.is_null() {
            return Err("PhitPup's power window is missing".into());
        }
        // SAFETY: a plain message to PhitPup's window; the answer is a count.
        let calls = || unsafe { SendMessageW(power, WM_HOOK_CALLS, 0, 0) };
        let before = calls();
        for _ in 0..5 {
            tap(COUNT_KEY, &[]);
        }
        pause(300);
        let seen = calls() - before;
        match seen {
            10 => Ok(()),
            0 => Err("not re-armed: the keyboard hook saw no keys".into()),
            n => Err(format!(
                "10 key events reached the keyboard hook {n} times: more than one hook"
            )),
        }
    }
}

fn icon(tray: HWND) -> NOTIFYICONIDENTIFIER {
    NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: tray,
        uID: 1, // tray.rs notify_data
        // SAFETY: an all-zero GUID; the icon is found by window and id.
        guidItem: unsafe { std::mem::zeroed() },
    }
}

/// Whether the notification area has PhitPup's icon.
fn icon_present(tray: HWND) -> bool {
    let mut rect: RECT = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: an initialised identifier and an out RECT.
    !tray.is_null() && unsafe { Shell_NotifyIconGetRect(&icon(tray), &mut rect) } == 0
}

/// Takes PhitPup's icon out of the notification area, as an Explorer
/// restart or a resume can.
fn remove_icon(tray: HWND) {
    // SAFETY: an all-zero NOTIFYICONDATAW is valid; only window and id count.
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = tray;
    nid.uID = 1;
    // SAFETY: an initialised NOTIFYICONDATAW.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    pause(300);
}
