//! One recorded take: PhitPup, the window, ffmpeg, the keys and the log.

use super::scenes::{self, Board, Press, Scene, Step, Target};
use super::screen::{
    Log, Rng, STAMPS, child_rows, clap, click, end_owner, glide, json, visible, watch,
};
use super::words::us_keys;
use crate::e2e::io::{clipboard_text, pause, tap, wait_until};
use crate::e2e::win::{detached, find, wide, window_titled};

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, LoadKeyboardLayoutW, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_RETURN, VK_SHIFT,
    VK_SPACE, VK_TAB, VkKeyScanExW,
};
use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SetForegroundWindow, SetWindowPos,
    WM_INPUTLANGCHANGEREQUEST,
};

const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Where the scene's window goes: the same place in every take.
const WINDOW: (i32, i32, i32, i32) = (360, 170, 1200, 720);

struct Opts {
    scene: &'static Scene,
    exe: PathBuf,
    out: PathBuf,
    lang: String,
    ffmpeg: String,
    grab: String,
    pages: PathBuf,
}

fn opts(root: &Path, args: &[String]) -> Result<Opts, String> {
    let mut it = args.iter();
    let name = it.next().ok_or("which scene?")?;
    let scene = scenes::find(name).ok_or_else(|| format!("no scene {name:?}"))?;
    let mut o = Opts {
        scene,
        exe: root.join("target/release/phitpup.exe"),
        out: root.join("promo/preview/raw"),
        lang: "th".into(),
        ffmpeg: "ffmpeg".into(),
        grab: "ddagrab".into(),
        pages: root.join("promo/preview/pages"),
    };
    while let Some(a) = it.next() {
        let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
        match a.as_str() {
            "--exe" => o.exe = v.into(),
            "--out" => o.out = v.into(),
            "--lang" => o.lang = v.clone(),
            "--ffmpeg" => o.ffmpeg = v.clone(),
            "--grab" => o.grab = v.clone(),
            "--pages" => o.pages = v.into(),
            _ => return Err(format!("unknown option {a}")),
        }
    }
    Ok(o)
}

pub fn run(root: &Path, args: &[String]) -> i32 {
    let o = match opts(root, args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("demo take: {e}");
            return 2;
        }
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = format!("{}-{}-{stamp}", o.scene.name, o.lang);
    let _ = std::fs::create_dir_all(&o.out);
    let file = match std::fs::File::create(o.out.join(format!("{name}.jsonl"))) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("demo take: the log: {e}");
            return 2;
        }
    };
    let log = Log {
        start: Instant::now(),
        file: Arc::new(Mutex::new(file)),
    };
    log.event(
        "take",
        &[
            ("scene", json(o.scene.name)),
            ("lang", json(&o.lang)),
            ("mode", json(o.scene.mode)),
            ("exe", json(&o.exe.display().to_string())),
            ("unix", stamp.to_string()),
        ],
    );
    let mut take = Take {
        o,
        log,
        name,
        phitpup: None,
        ffmpeg: None,
        window: std::ptr::null_mut(),
        stamps: 0,
    };
    let result = take.record();
    take.finish();
    match result {
        Ok(()) => {
            take.log.event("done", &[("ok", "true".into())]);
            println!("ok {}", take.name);
            0
        }
        Err(e) => {
            take.log
                .event("done", &[("ok", "false".into()), ("why", json(&e))]);
            eprintln!("FAIL {}: {e}", take.name);
            1
        }
    }
}

struct Take {
    o: Opts,
    log: Log,
    name: String,
    phitpup: Option<Child>,
    ffmpeg: Option<Child>,
    window: HWND,
    /// Stamps shown before the last typing began.
    stamps: usize,
}

impl Take {
    fn record(&mut self) -> Result<(), String> {
        self.start_phitpup()?;
        self.open_window()?;
        self.start_capture()?;
        let watching = Arc::new(AtomicBool::new(true));
        let watcher = watch(self.log.clone(), watching.clone());
        pause(1000);
        clap(&self.log, "clap_start");
        pause(800);
        let mut rng = Rng::new(self.o.scene.name);
        let steps = self.o.scene.steps;
        let mut result = Ok(());
        for (i, &step) in steps.iter().enumerate() {
            self.log.event(
                "step",
                &[("i", i.to_string()), ("what", json(&format!("{step:?}")))],
            );
            if let Err(e) = self.step(step, &mut rng) {
                result = Err(format!("step {i} {step:?}: {e}"));
                break;
            }
        }
        pause(600);
        clap(&self.log, "clap_end");
        pause(500);
        if result.is_ok() && !self.o.scene.text.is_empty() {
            result = self.read_back();
        }
        watching.store(false, Ordering::Relaxed);
        let _ = watcher.join();
        result
    }

    fn start_phitpup(&mut self) -> Result<(), String> {
        let home = self.o.out.join(format!("home-{}", self.name));
        std::fs::create_dir_all(&home).map_err(|e| format!("home: {e}"))?;
        let cfg = format!("mode = \"{}\"\nlearn = false\n", self.o.scene.mode);
        std::fs::write(home.join("config.toml"), cfg).map_err(|e| format!("config: {e}"))?;
        let err = std::fs::File::create(self.o.out.join(format!("{}.phitpup.log", self.name)))
            .map_err(|e| format!("phitpup log: {e}"))?;
        let child = Command::new(&self.o.exe)
            .env("PHITPUP_HOME", &home)
            .env("PHITPUP_DEBUG", "1")
            .env("PHITPUP_LANG", &self.o.lang)
            .stdout(Stdio::null())
            .stderr(err)
            .spawn()
            .map_err(|e| format!("{}: {e}", self.o.exe.display()))?;
        self.phitpup = Some(child);
        wait_until("PhitPup to start", Duration::from_secs(10), || {
            !find("PhitPupTray").is_null()
        })?;
        pause(3000); // the word lists take a moment
        Ok(())
    }

    fn open_window(&mut self) -> Result<(), String> {
        let (x, y, w, h) = WINDOW;
        let title = match self.o.scene.target {
            Target::Desktop => return Ok(()),
            Target::Notepad => {
                let note = self.o.out.join(if self.o.lang == "th" {
                    "โน้ต.txt"
                } else {
                    "notes.txt"
                });
                std::fs::write(&note, "").map_err(|e| format!("note: {e}"))?;
                Command::new("notepad.exe")
                    .arg(&note)
                    .spawn()
                    .map_err(|e| format!("Notepad: {e}"))?;
                note.file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
            Target::Page(page) => {
                let file = self.o.pages.join(format!("{page}-{}.html", self.o.lang));
                let args = format!(
                    "--no-first-run --app=\"file:///{}\" --window-position={x},{y} --window-size={w},{h}",
                    file.display().to_string().replace('\\', "/")
                );
                if !detached(Path::new(EDGE), &args) {
                    return Err("could not start Edge".into());
                }
                page_title(page, &self.o.lang)
            }
            Target::AddressBar => {
                let args = format!(
                    "--no-first-run --new-window --window-position={x},{y} --window-size={w},{h} about:blank"
                );
                if !detached(Path::new(EDGE), &args) {
                    return Err("could not start Edge".into());
                }
                "about:blank".into()
            }
        };
        let mut hwnd: HWND = std::ptr::null_mut();
        wait_until(
            &format!("a window titled {title:?}"),
            Duration::from_secs(20),
            || {
                hwnd = window_titled(&title);
                !hwnd.is_null()
            },
        )?;
        // SAFETY: plain window calls on a window that exists.
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                0x0004, /* SWP_NOZORDER */
            );
            tap(0x87 /* F24 */, &[]);
            SetForegroundWindow(hwnd);
        }
        pause(1500);
        if self.o.scene.target == Target::AddressBar {
            tap(b'L' as u16, &[VK_CONTROL]);
            pause(300);
        }
        self.window = hwnd;
        Ok(())
    }

    fn start_capture(&mut self) -> Result<(), String> {
        let video = self.o.out.join(format!("{}.mkv", self.name));
        let mut cmd = Command::new(&self.o.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "warning", "-y"]);
        if self.o.grab == "gdigrab" {
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                "30",
                "-draw_mouse",
                "1",
                "-i",
                "desktop",
            ]);
        } else {
            cmd.args([
                "-f",
                "lavfi",
                "-i",
                "ddagrab=output_idx=0:framerate=30:draw_mouse=1,hwdownload,format=bgra",
            ]);
        }
        cmd.args(["-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0"]);
        let err = std::fs::File::create(self.o.out.join(format!("{}.ffmpeg.log", self.name)))
            .map_err(|e| format!("ffmpeg log: {e}"))?;
        let child = cmd
            .arg(&video)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(err)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        self.log.event(
            "capture",
            &[("grab", json(&self.o.grab)), ("file", json(&self.name))],
        );
        self.ffmpeg = Some(child);
        wait_until("ffmpeg to write", Duration::from_secs(10), || {
            std::fs::metadata(&video).is_ok_and(|m| m.len() > 0)
        })?;
        Ok(())
    }

    fn step(&mut self, step: Step, rng: &mut Rng) -> Result<(), String> {
        match step {
            Step::Layout(b) => self.layout(b),
            Step::Keys(text) => {
                self.stamps = STAMPS.load(Ordering::Relaxed);
                self.type_keys(text, rng);
                Ok(())
            }
            Step::Offer(word) => {
                wait_until(
                    &format!("the bubble offering {word:?}"),
                    Duration::from_secs(5),
                    || visible("PhitPupBubble") || visible("PhitPupUnderline"),
                )?;
                self.log.event("offer_seen", &[("word", json(word))]);
                Ok(())
            }
            Step::Stamp => {
                // Shown since the typing began counts: it may already be gone.
                wait_until("the stamp", Duration::from_secs(5), || {
                    STAMPS.load(Ordering::Relaxed) > self.stamps
                })?;
                self.log.event("stamp_seen", &[]);
                Ok(())
            }
            Step::Press(p) => {
                let (vk, mods): (u16, &[u16]) = match p {
                    Press::Tab => (VK_TAB, &[]),
                    Press::Space => (VK_SPACE, &[]),
                    Press::Enter => (VK_RETURN, &[]),
                    Press::Hotkey => (VK_BACK, &[VK_SHIFT]),
                    Press::Caps => (VK_CAPITAL, &[]),
                };
                self.press(vk, mods, &format!("{p:?}"));
                pause(250);
                Ok(())
            }
            Step::Hold(ms) => {
                pause(ms);
                Ok(())
            }
            Step::Tray => self.tray(),
            Step::MenuRow(n) => self.menu_row(n),
            Step::Click => {
                click(&self.log, false);
                Ok(())
            }
        }
    }

    fn press(&self, vk: u16, mods: &[u16], name: &str) {
        self.log
            .event("key", &[("key", json(name)), ("vk", vk.to_string())]);
        tap(vk, mods);
    }

    /// Types the keys of `text` at a person's pace: 80-230 ms a key, 120 ms more after a space.
    fn type_keys(&self, text: &str, rng: &mut Rng) {
        // SAFETY: plain layout call; 0x0409 is US English.
        let us = unsafe { LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0) };
        for c in us_keys(text).chars() {
            // SAFETY: plain query.
            let scan = unsafe { VkKeyScanExW(c as u16, us) };
            if scan == -1 {
                continue;
            }
            let vk = (scan & 0xFF) as u16;
            let mods: &[u16] = if scan & 0x100 != 0 { &[VK_SHIFT] } else { &[] };
            self.log.event(
                "key",
                &[("key", json(&c.to_string())), ("vk", vk.to_string())],
            );
            tap(vk, mods);
            pause(80 + rng.below(150) + if c == ' ' { 120 } else { 0 });
        }
    }

    fn layout(&self, b: Board) -> Result<(), String> {
        let (id, klid) = match b {
            Board::Us => (0x0409, "00000409"),
            Board::Thai => (0x041E, "0000041E"),
        };
        // SAFETY: plain layout and window calls.
        unsafe {
            let hkl = LoadKeyboardLayoutW(wide(klid).as_ptr(), 0);
            for _ in 0..30 {
                let fg = GetForegroundWindow();
                let thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
                if GetKeyboardLayout(thread) as usize & 0xFFFF == id {
                    self.log.event("layout", &[("klid", json(klid))]);
                    return Ok(());
                }
                PostMessageW(fg, WM_INPUTLANGCHANGEREQUEST, 0, hkl as LPARAM);
                pause(150);
            }
        }
        Err(format!("the window did not switch to {klid}"))
    }

    fn tray(&self) -> Result<(), String> {
        let tray = find("PhitPupTray");
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: tray,
            uID: 1,
            guidItem: windows_sys::core::GUID::from_u128(0),
        };
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: a filled identifier and a RECT to write.
        if unsafe { Shell_NotifyIconGetRect(&id, &mut r) } != 0 {
            return Err("the tray icon is hidden (show it on the taskbar first)".into());
        }
        glide(&self.log, (r.left + r.right) / 2, (r.top + r.bottom) / 2);
        click(&self.log, true);
        wait_until("the tray menu", Duration::from_secs(3), || {
            visible("PhitPupMenu")
        })
    }

    fn menu_row(&self, n: usize) -> Result<(), String> {
        let menu = find("PhitPupMenu");
        let rows = child_rows(menu);
        let r = rows
            .get(n)
            .ok_or_else(|| format!("the menu has {} rows", rows.len()))?;
        glide(&self.log, (r.left + r.right) / 2, (r.top + r.bottom) / 2);
        Ok(())
    }

    /// Copies the field's text and checks it is the scene's `text`. Runs after
    /// the closing flash: the selection it makes is never in the edit.
    fn read_back(&mut self) -> Result<(), String> {
        tap(b'A' as u16, &[VK_CONTROL]);
        pause(200);
        tap(b'C' as u16, &[VK_CONTROL]);
        pause(400);
        let got = clipboard_text().unwrap_or_default();
        self.log.event("readback", &[("text", json(&got))]);
        let norm = |s: &str| s.replace("\r\n", "\n");
        if norm(&got) != norm(self.o.scene.text) {
            return Err(format!(
                "the field holds {got:?}, not {:?}",
                self.o.scene.text
            ));
        }
        Ok(())
    }

    fn finish(&mut self) {
        if let Some(mut f) = self.ffmpeg.take() {
            if let Some(stdin) = f.stdin.as_mut() {
                let _ = stdin.write_all(b"q");
            }
            let _ = f.wait();
            self.log.event("capture_stopped", &[]);
        }
        end_owner(&self.log, self.window);
        let tray = find("PhitPupTray");
        if !tray.is_null() {
            // SAFETY: posting to a window that exists. WM_QUIT_REQUEST in tray.rs.
            unsafe { PostMessageW(tray, 0x800C, 0, 0) };
        }
        if let Some(mut p) = self.phitpup.take() {
            let _ = wait_until("PhitPup to quit", Duration::from_secs(5), || {
                p.try_wait().ok().flatten().is_some()
            });
            let _ = p.kill();
        }
    }
}

fn page_title(page: &str, lang: &str) -> String {
    match (page, lang) {
        ("chat", "th") => "แชต (หน้าเดโม)".into(),
        ("chat", _) => "Chat (demo page)".into(),
        (p, _) => p.into(),
    }
}
