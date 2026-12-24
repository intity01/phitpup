//! `cargo xtask e2e keys`: PhitPup's keys stay PhitPup's while typing.
//!
//! Types into a page that behaves like a chat box or an address bar: a list
//! of suggestions opens under the text while typing, and UI Automation then
//! says that the focus is on the list, not on the text box. Tab and
//! Shift+Backspace must still reach PhitPup. `keys plain` has no list.
//! The last cases start a rival: another program that hooks the keyboard
//! after PhitPup, so Windows offers it every key first, and takes the same
//! keys for itself. `cargo xtask e2e password` types into a password field
//! while such a list is open: PhitPup must stay out. `--browser <exe>` uses another browser than Edge.

use super::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, MSG, SetTimer, SetWindowsHookExW, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_TIMER,
};

pub(super) const TITLE: &str = "PhitPup e2e keys";
/// `popup` in the text turns the list of suggestions on for what follows
/// (the test empties the text first, which hides the list).
pub(super) const PAGE: &str = "<!doctype html><meta charset=utf-8><title>PhitPup e2e keys</title>\
<textarea id=t autofocus spellcheck=false role=combobox aria-expanded=false aria-controls=l style=\"width:90vw;height:60vh;font-size:20px\"></textarea>\
<ul id=l role=listbox hidden><li id=a role=option>one<li id=b role=option>two</ul>\
<script>const on=location.hash==='#popup';let n=0;t.oncopy=()=>{const e=Date.now()+700;while(t.value.startsWith('gg]h;')&&Date.now()<e);};t.oninput=()=>{document.title='PhitPup e2e keys n='+t.value.length;if(!on)return;const s=t.value!=='';l.hidden=!s;t.setAttribute('aria-expanded',s);\
if(s){n^=1;const o=n?a:b;a.ariaSelected=b.ariaSelected=false;o.ariaSelected=true;t.setAttribute('aria-activedescendant',o.id)}else t.removeAttribute('aria-activedescendant')};\
t.onkeydown=e=>{if(e.key==='Tab')e.preventDefault()}</script>";
/// The same page with a password field, its list open once there is text in
/// it. F8 goes to an ordinary box, and from there the page itself goes to the
/// password field with the list open at once.
pub(super) fn password_page() -> String {
    PAGE.replace("<textarea id=t", "<input id=p><input type=password id=t")
        .replace("</textarea>", "")
        .replace("location.hash==='#popup'", "true")
        .replace(
            "</script>",
            ";onkeydown=e=>{if(e.key==='F8'){p.focus();setTimeout(()=>{l.hidden=false;\
             t.setAttribute('aria-expanded',true);t.setAttribute('aria-activedescendant','a');\
             t.focus()},600)}}</script>",
        )
}
/// `inject::TAG` in the app: the keys PhitPup itself types.
const PHITPUP_TAG: usize = 0x5050_5550;

/// How long after the last letter the key is pressed. Tab is PhitPup's only
/// once the bubble is on screen, so it cannot be pressed sooner than that.
const TAB_AFTER: [u64; 3] = [300, 600, 1000];
const HOTKEY_AFTER: [u64; 4] = [0, 60, 250, 600];

impl Run {
    /// The keys cases; the number that failed.
    pub(super) fn keys_cases(&mut self) -> i32 {
        let mut failed = 0;
        let mut total = 0;
        for rival in [false, true] {
            let mut other = None;
            if rival {
                match start_rival() {
                    Ok(child) => other = Some(child),
                    Err(why) => {
                        println!("  FAIL  the rival did not start: {why}");
                        failed += 1;
                        break;
                    }
                }
            }
            let with = if rival { ", rival hook" } else { "" };
            for (name, vk, mods, times) in [
                ("Tab", VK_TAB, &[][..], &TAB_AFTER[..]),
                (
                    "Shift+Backspace",
                    VK_BACK,
                    &[VK_SHIFT][..],
                    &HOTKEY_AFTER[..],
                ),
            ] {
                for &after in times {
                    if self.stopped {
                        break;
                    }
                    total += 1;
                    let from = log_len(&self.log);
                    let result = self.press_after(vk, mods, after);
                    match result {
                        Ok(()) => println!("  ok    {name} {after} ms after the word{with}"),
                        Err(why) => {
                            failed += 1;
                            println!("  FAIL  {name} {after} ms after the word{with}: {why}");
                            for line in log_since(&self.log, from).lines() {
                                println!("          {line}");
                            }
                        }
                    }
                }
            }
            if let Some(mut child) = other {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        let more: [(&str, Case); 2] = [
            ("Shift+Backspace held down stops when let go", Run::held),
            (
                "The caret moved while a selection was copied",
                Run::moved_on,
            ),
        ];
        for (name, case) in more {
            if self.stopped {
                break;
            }
            total += 1;
            match case(self) {
                Ok(()) => println!("  ok    {name}"),
                Err(why) => {
                    failed += 1;
                    println!("  FAIL  {name}: {why}");
                }
            }
        }
        if self.stopped {
            failed += 1;
            println!("  stopped: another window came to the front");
        }
        println!("{} of {total} passed", total - failed.min(total));
        failed
    }

    /// With the list open the focus is said to be on the list, not on the
    /// password field. The word must not be noticed, and Shift+Backspace
    /// erases one character, as without PhitPup.
    pub(super) fn password_case(&mut self) -> i32 {
        let mut failed = 0;
        let cases = [false, true]
            .into_iter()
            .flat_map(|sent| [0, 300, 1000].map(|after| (sent, after)));
        for (sent, after) in cases {
            let name = if sent {
                "Sent to a password with a list"
            } else {
                "Password with a list open"
            };
            let from = log_len(&self.log);
            let result = (|| {
                self.fresh()?;
                if sent {
                    tap(VK_F8, &[]);
                    pause(1000);
                }
                type_text(SLIP);
                pause(after);
                tap(VK_BACK, &[VK_SHIFT]);
                pause(1200);
                let log = log_since(&self.log, from);
                if log.contains("a fix is offered") || log.contains("hotkey caught") {
                    return Err("PhitPup looked at what was typed".to_string());
                }
                match self.length()? {
                    n if n == SLIP.len() - 1 => Ok(()),
                    n => Err(format!("{n} characters are left of {}", SLIP.len())),
                }
            })();
            match result {
                Ok(()) => println!("  ok    {name}, {after} ms"),
                Err(why) => {
                    failed += 1;
                    println!("  FAIL  {name}, {after} ms: {why}");
                    for line in log_since(&self.log, from).lines() {
                        println!("          {line}");
                    }
                }
            }
        }
        println!("{} of 6 passed", 6 - failed);
        failed
    }

    /// How many characters the page says it holds.
    fn length(&self) -> Result<usize, String> {
        let title = window_text(self.window.ok_or("the window is not open")?);
        let n = title.split("n=").nth(1).and_then(|t| {
            let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        });
        n.ok_or(format!("no length in the title {title:?}"))
    }

    /// A key held down repeats. Each repeat erases, as Backspace would, and
    /// none may be left over to erase more once the keys are up.
    fn held(&mut self) -> Result<(), String> {
        const REPEATS: usize = 20;
        self.fresh()?;
        type_text("the quick brown fox jumps over the lazy dog again");
        tap(VK_END, &[]); // PhitPup forgets the words
        pause(500);
        let before = self.length()?;
        send(&[key(VK_SHIFT, false)]);
        for _ in 0..REPEATS {
            send(&[key(VK_BACK, false)]);
            pause(33);
        }
        send(&[key(VK_BACK, true), key(VK_SHIFT, true)]);
        pause(1000);
        let up = self.length()?;
        pause(6000);
        let later = self.length()?;
        if later != up {
            return Err(format!(
                "{} more characters were erased after the keys were let go",
                up - later
            ));
        }
        if before - up != REPEATS {
            return Err(format!("{REPEATS} presses erased {}", before - up));
        }
        Ok(())
    }

    /// The page takes 700 ms to copy; meanwhile the person presses End. The
    /// converted text may not land there.
    fn moved_on(&mut self) -> Result<(), String> {
        const TYPED: &str = "gg]h; l;ylfu";
        self.fresh()?;
        type_text(TYPED);
        pause(500);
        tap(b'A' as u16, &[VK_CONTROL]);
        pause(300);
        tap(VK_BACK, &[VK_SHIFT]);
        pause(250);
        tap(VK_END, &[]);
        pause(2500);
        self.expect(TYPED)
    }

    fn press_after(&mut self, vk: u16, mods: &[u16], after: u64) -> Result<(), String> {
        self.fresh()?;
        type_text(SLIP);
        pause(after);
        tap(vk, mods);
        pause(900);
        self.expect(HELLO)
    }
}

fn start_rival() -> Result<Child, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(exe)
        .args(["e2e", "rival"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    pause(700);
    Ok(child)
}

/// The rival: takes Tab and Shift+Backspace from everyone hooked before it.
/// Ends by itself after two minutes, should the test not end it.
pub(super) fn rival() -> ! {
    unsafe extern "system" fn hook(code: i32, wparam: usize, lparam: LPARAM) -> isize {
        if code == 0 && wparam as u32 == WM_KEYDOWN {
            // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
            let k = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            // SAFETY: plain query.
            let shift = unsafe { GetAsyncKeyState(VK_SHIFT.into()) } < 0;
            let vk = k.vkCode as u16;
            if k.dwExtraInfo != PHITPUP_TAG && (vk == VK_TAB || vk == VK_BACK && shift) {
                return 1;
            }
        }
        // SAFETY: forwarding the unchanged arguments.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
    // SAFETY: a 'static hook procedure on a thread with a message loop.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0);
        SetTimer(std::ptr::null_mut(), 0, 120_000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 && msg.message != WM_TIMER {}
    }
    std::process::exit(0)
}
