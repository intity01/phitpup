//! One e2e session: starting PhitPup and the window, typing, reading the text back, and finishing.

use super::*;

impl Run {
    pub(super) fn start(&mut self, file: &Path) -> Result<(), String> {
        let log = std::fs::File::create(&self.log).map_err(|e| format!("the log: {e}"))?;
        let mut phitpup = Command::new(&self.exe);
        if matches!(self.target, Target::Resume) {
            phitpup.env("PHITPUP_E2E_DROP_HOOK", "1");
        }
        let child = phitpup
            .env("PHITPUP_HOME", &self.home)
            .env("PHITPUP_DEBUG", "1")
            .env_remove("PHITPUP_LANG")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .map_err(|e| format!("phitpup.exe: {e}"))?;
        self.phitpup = Some(child);
        wait_until("PhitPup to start", Duration::from_secs(10), || {
            !find(TRAY_CLASS).is_null()
        })?;
        // The word lists for slips take a moment.
        std::thread::sleep(Duration::from_secs(3));
        if copies_running() != 1 {
            return Err(
                "another PhitPup started during the test; its keys would mix with ours".into(),
            );
        }

        // Not waited for: Windows 11's Notepad may hand the file to a window
        // that is already open and stay running, or keep running itself;
        // Edge too.
        let title = match &self.target {
            Target::Notepad | Target::Auto | Target::Resume => {
                let child = Command::new("notepad.exe")
                    .arg(file)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                self.launched = Some(child.map_err(|e| format!("Notepad: {e}"))?);
                // Notepad's title starts with the file's name.
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .ok_or("the test file has no name")?
            }
            Target::Edge => {
                let page = self.dir.join("e2e.html");
                std::fs::write(&page, PAGE).map_err(|e| format!("e2e.html: {e}"))?;
                // Detached: Edge keeps running in the background.
                let args = format!("--new-window --no-first-run \"{}\"", page.display());
                if !detached(Path::new(EDGE), &args) {
                    return Err("could not start Microsoft Edge".into());
                }
                PAGE_TITLE.to_string()
            }
            Target::NoField => {
                let page = self.dir.join("e2e-nofield.html");
                std::fs::write(&page, NOFIELD_PAGE)
                    .map_err(|e| format!("e2e-nofield.html: {e}"))?;
                let args = format!("--new-window --no-first-run \"{}\"", page.display());
                if !detached(Path::new(EDGE), &args) {
                    return Err("could not start Microsoft Edge".into());
                }
                NOFIELD_TITLE.to_string()
            }
            Target::Keys(popup) => {
                let page = self.dir.join("e2e-keys.html");
                std::fs::write(&page, keys::PAGE).map_err(|e| format!("e2e-keys.html: {e}"))?;
                let url = page.display().to_string().replace('\\', "/");
                let hash = if *popup { "#popup" } else { "" };
                let args = format!("--new-window --no-first-run \"file:///{url}{hash}\"");
                if !detached(&self.browser, &args) {
                    return Err("could not start the browser".into());
                }
                keys::TITLE.to_string()
            }
            Target::Password => {
                let page = self.dir.join("e2e-password.html");
                std::fs::write(&page, keys::password_page())
                    .map_err(|e| format!("e2e-password.html: {e}"))?;
                let args = format!("--new-window --no-first-run \"{}\"", page.display());
                if !detached(&self.browser, &args) {
                    return Err("could not start the browser".into());
                }
                keys::TITLE.to_string()
            }
            Target::Window(title) => title.clone(),
        };
        let mut hwnd: HWND = std::ptr::null_mut();
        wait_until(
            &format!("a window titled {title:?}"),
            Duration::from_secs(15),
            || {
                hwnd = window_titled(&title);
                !hwnd.is_null()
            },
        )?;
        self.window = Some(hwnd);
        std::thread::sleep(Duration::from_millis(1500));
        front(hwnd)?;
        if matches!(
            self.target,
            Target::Edge | Target::NoField | Target::Keys(_) | Target::Password
        ) {
            // The focus may be in the address bar: click into the text box,
            // which fills the middle of the page.
            click_middle(hwnd);
            pause(300);
        }
        Ok(())
    }

    /// The window in front, empty, on the US layout.
    pub(super) fn fresh(&mut self) -> Result<(), String> {
        let hwnd = self.window.ok_or("the window is not open")?;
        // Someone clicked elsewhere: stop rather than type into their window.
        // SAFETY: plain query.
        let now = unsafe { GetForegroundWindow() };
        focus_for_case(now == hwnd, &mut self.typed, &mut self.stopped, || {
            front(hwnd)
        })?;
        tap(b'A' as u16, &[VK_CONTROL]);
        tap(VK_DELETE, &[]);
        english(hwnd)?;
        // Moving the caret makes PhitPup forget what it saw.
        pause(200);
        Ok(())
    }

    /// Presses `vk` and waits for PhitPup to log `line`.
    pub(super) fn accept_key(&mut self, vk: u16, line: &str) -> Result<(), String> {
        self.accept_key_with(vk, &[], line)
    }

    pub(super) fn accept_key_with(
        &mut self,
        vk: u16,
        mods: &[u16],
        line: &str,
    ) -> Result<(), String> {
        pause(500);
        let from = log_len(&self.log);
        tap(vk, mods);
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if log_since(&self.log, from).contains(line) {
                pause(400); // the keys PhitPup typed
                return Ok(());
            }
            pause(50);
        }
        Err(format!("PhitPup did not log \"{line}\""))
    }

    /// The test settings file as saved.
    pub(super) fn settings(&self) -> Result<String, String> {
        std::fs::read_to_string(self.home.join("config.toml"))
            .map_err(|e| format!("read the test settings: {e}"))
    }

    /// The text in the window is `want`.
    pub(super) fn expect(&mut self, want: &str) -> Result<(), String> {
        let got = self.text()?;
        // Word processors capitalise a sentence's first letter themselves.
        let mut chars = want.chars();
        let capitalised: String = chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
        if got == want
            || !matches!(self.target, Target::Notepad | Target::Auto | Target::Resume)
                && got == capitalised
        {
            Ok(())
        } else {
            Err(format!("expected {want:?}, got {got:?}"))
        }
    }

    pub(super) fn text(&mut self) -> Result<String, String> {
        let hwnd = self.window.ok_or("the window is not open")?;
        if let Err(e) = front(hwnd) {
            self.stopped = true;
            return Err(e);
        }
        set_clipboard_text("");
        tap(b'A' as u16, &[VK_CONTROL]);
        tap(b'C' as u16, &[VK_CONTROL]);
        // Some apps (VS Code) fill the clipboard a while after the key.
        let mut text = String::new();
        for _ in 0..10 {
            pause(200);
            text = clipboard_text().unwrap_or_default();
            if !text.is_empty() {
                break;
            }
        }
        Ok(text.replace("\r\n", "\n"))
    }

    /// The settings window's title follows `language` in the settings file.
    pub(super) fn language(&mut self) -> Result<(), String> {
        // Started again, PhitPup shows the running copy's settings window.
        Command::new(&self.exe)
            .env("PHITPUP_HOME", &self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("open the settings window: {e}"))?;
        let mut hwnd: HWND = std::ptr::null_mut();
        let deadline = Instant::now() + Duration::from_secs(5);
        while hwnd.is_null() && Instant::now() < deadline {
            hwnd = find(SETTINGS_CLASS);
            pause(100);
        }
        if hwnd.is_null() {
            return Err("the settings window did not open".into());
        }
        let result = (|| {
            for (lang, title) in [
                (
                    "th",
                    "\u{0E15}\u{0E31}\u{0E49}\u{0E07}\u{0E04}\u{0E48}\u{0E32}\u{0E1C}\u{0E34}\u{0E14}\u{0E1B}\u{0E38}\u{0E4A}\u{0E1A}",
                ),
                ("en", "PhitPup Settings"),
            ] {
                self.set_language(lang)?;
                let deadline = Instant::now() + Duration::from_secs(6);
                while window_text(hwnd) != title {
                    if Instant::now() > deadline {
                        return Err(format!(
                            "language = \"{lang}\": the title is {:?}, not {title:?}",
                            window_text(hwnd)
                        ));
                    }
                    pause(100);
                }
            }
            Ok(())
        })();
        // SAFETY: posting to a window that may have closed is harmless.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        pause(300);
        result
    }

    fn set_language(&self, lang: &str) -> Result<(), String> {
        let path = self.home.join("config.toml");
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut lines: Vec<String> = text
            .lines()
            .filter(|l| !l.starts_with("language"))
            .map(String::from)
            .collect();
        lines.push(format!("language = \"{lang}\""));
        std::fs::write(&path, lines.join("\n") + "\n").map_err(|e| e.to_string())
    }

    /// Empties the text; saves and closes Notepad's tab or Edge's window;
    /// stops the test copy and puts back the clipboard and the PhitPup that
    /// was running.
    pub(super) fn finish(&mut self) {
        if let Some(hwnd) = self.window.take() {
            if front(hwnd).is_ok() {
                tap(b'A' as u16, &[VK_CONTROL]);
                tap(VK_DELETE, &[]);
                if matches!(self.target, Target::Notepad | Target::Auto | Target::Resume) {
                    tap(b'S' as u16, &[VK_CONTROL]);
                    pause(300);
                }
                if !matches!(self.target, Target::Window(_)) {
                    tap(b'W' as u16, &[VK_CONTROL]);
                    pause(300);
                }
            } else if !matches!(self.target, Target::Window(_)) {
                // SAFETY: closing the test window we opened when it could not be focused.
                unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                pause(300);
            }
        }
        if let Some(mut child) = self.phitpup.take() {
            quit(find(TRAY_CLASS));
            let deadline = Instant::now() + Duration::from_secs(3);
            while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
                pause(100);
            }
            let _ = child.kill();
        }
        set_clipboard_text(self.clipboard.as_deref().unwrap_or(""));
        if let Some(exe) = &self.restart {
            if detached(exe, "") {
                println!("Started your PhitPup again ({}).", exe.display());
            } else {
                println!("Could not start your PhitPup again: {}", exe.display());
            }
        }
    }
}
