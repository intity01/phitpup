//! What each e2e run types and expects: the suggest, auto and no-field cases.

use super::*;

impl Run {
    /// Runs the cases that fit the target; the number that failed.
    pub(super) fn cases(&mut self) -> i32 {
        if matches!(self.target, Target::Auto) {
            return self.auto_cases();
        }
        if matches!(self.target, Target::NoField) {
            return self.nofield();
        }
        if matches!(self.target, Target::Keys(_)) {
            return self.keys_cases();
        }
        if matches!(self.target, Target::Password) {
            return self.password_case();
        }
        if matches!(self.target, Target::Resume) {
            return self.resume_cases();
        }
        let cases: [(&str, Case); 11] = [
            ("Tab accepts the suggestion", |r| {
                r.fresh()?;
                type_text(SLIP);
                r.accept_key(VK_TAB, "accepted:")?;
                r.expect(HELLO)
            }),
            ("Esc leaves the word as typed", |r| {
                r.fresh()?;
                type_text(SLIP);
                pause(500);
                tap(VK_ESCAPE, &[]);
                pause(300);
                r.expect(SLIP)
            }),
            ("Shift+Backspace fixes the last word", |r| {
                r.fresh()?;
                type_text(SLIP);
                pause(300);
                r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                r.expect(HELLO)
            }),
            (
                "Shift+Backspace on a selection fixes the layout and เเ",
                |r| {
                    r.fresh()?;
                    // เเล้ว สวัสดี typed with the English keyboard, เ twice for แ.
                    type_text("gg]h; l;ylfu");
                    pause(300);
                    tap(VK_ESCAPE, &[]);
                    tap(b'A' as u16, &[VK_CONTROL]);
                    pause(300);
                    r.accept_key_with(VK_BACK, &[VK_SHIFT], "selection: typing")?;
                    r.expect("\u{0E41}\u{0E25}\u{0E49}\u{0E27} \u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}")
                },
            ),
            ("English is left alone", |r| {
                r.fresh()?;
                type_text("hello world ");
                pause(500);
                r.expect("hello world ")
            }),
            ("A fix taken 5 times is made on Space, and undone", |r| {
                // The first case took it once already; take it until it
                // is learned.
                for _ in 0..5 {
                    if r.settings()?
                        .contains(&format!("auto_words = [\"{SLIP}\"]"))
                    {
                        break;
                    }
                    r.fresh()?;
                    type_text(SLIP);
                    r.accept_key(VK_TAB, "accepted:")?;
                    pause(800); // saved by the worker
                }
                r.fresh()?;
                type_text(SLIP);
                r.accept_key_with(VK_SPACE, &[], "fixed on its own")?;
                // Not read back here: copying the text is a shortcut, which
                // ends the undo.
                r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                r.expect(&format!("{SLIP} "))?;
                // Learned on the next key.
                type_text("x");
                pause(1500);
                if !r.settings()?.contains("auto_words = []") {
                    return Err("undoing did not take the word out of auto_words".into());
                }
                Ok(())
            }),
            ("Esc three times stops the suggestion", |r| {
                for _ in 0..3 {
                    r.fresh()?;
                    type_text(SLIP);
                    pause(500);
                    tap(VK_ESCAPE, &[]);
                    pause(300);
                }
                pause(1500); // saved by the worker
                if !r
                    .settings()?
                    .contains(&format!("ignore_words = [\"{SLIP}\"]"))
                {
                    return Err(format!("{SLIP} is not in ignore_words"));
                }
                // Nothing to accept: Notepad types a tab. Elsewhere Tab may move
                // the focus out of the text (browsers do), so stop here.
                if !matches!(r.target, Target::Notepad) {
                    return Ok(());
                }
                r.fresh()?;
                type_text(SLIP);
                pause(500);
                tap(VK_TAB, &[]);
                pause(300);
                r.expect(&format!("{SLIP}\t"))
            }),
            ("The language switches at once", |r| r.language()),
            ("A piece typed into a word is not judged", |r| {
                r.fresh()?;
                type_text("sh");
                // The caret "moves" (it stays after sh), so PhitPup forgets
                // the sh and sees only what comes next.
                tap(VK_END, &[]);
                let from = log_len(&r.log);
                // By itself "ould" looks like a slip for "old".
                type_text("ould");
                pause(900);
                if !log_since(&r.log, from).contains("continues a word") {
                    return Err("PhitPup did not see that the caret was inside a word".into());
                }
                // No suggestion to take: Notepad types a tab.
                tap(VK_TAB, &[]);
                pause(300);
                r.expect("should\t")
            }),
            ("Shift+Backspace fixes the word the caret was put in", |r| {
                r.fresh()?;
                // ความสุข typed with the English keyboard.
                type_text("8;k,l6-");
                pause(500);
                tap(VK_ESCAPE, &[]);
                tap(VK_LEFT, &[]);
                tap(VK_LEFT, &[]);
                pause(300);
                r.accept_key_with(VK_BACK, &[VK_SHIFT], "fixing the word at the caret")?;
                r.expect("\u{0E04}\u{0E27}\u{0E32}\u{0E21}\u{0E2A}\u{0E38}\u{0E02}")
            }),
            (
                "Shift+Backspace keeps the text before a word Notepad refused a mark of",
                |r| {
                    r.fresh()?;
                    type_text("hi ");
                    soak::thai(r.window.ok_or("the window is not open")?)?;
                    // Types two sara am in a row, of which Notepad keeps one.
                    type_text("meeting");
                    pause(300);
                    r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                    r.expect("hi meeting")
                },
            ),
        ];
        // In a quiet app only the hotkey works; the language case needs our
        // own settings window, so it runs with Notepad only.
        let wanted = |i: usize| match (&self.target, self.quiet) {
            (_, true) => i == 2 || i == 3,
            (Target::Notepad, false) => true,
            // The last case needs no Tab, which moves the focus in a browser.
            _ => i < 6 || i == 9,
        };
        let cases: Vec<_> = cases
            .into_iter()
            .enumerate()
            .filter(|&(i, _)| wanted(i))
            .collect();
        let mut failed = 0;
        for &(i, (name, case)) in &cases {
            if self.stopped {
                failed += 1;
                println!("  skip  {name}");
                continue;
            }
            match case(self) {
                Ok(()) => println!("  ok    {name}"),
                Err(why) => {
                    failed += 1;
                    let shot = self.dir.join(format!("fail-{}.bmp", i + 1));
                    screenshot(&shot);
                    println!(
                        "  FAIL  {name}: {why}\n        screenshot {}",
                        shot.display()
                    );
                }
            }
        }
        println!(
            "{} of {} passed; PhitPup's log: {}",
            cases.len() as i32 - failed,
            cases.len(),
            self.log.display()
        );
        failed
    }

    /// Auto mode checks on Notepad: plain Enter, Shift+Enter, newline boundary, and undo.
    fn auto_cases(&mut self) -> i32 {
        let cases: [(&str, Case); 4] = [
            (
                "Plain Enter in auto mode fixes the word and adds a line break",
                |r| {
                    r.fresh()?;
                    type_text(SLIP);
                    r.accept_key(VK_RETURN, "fixed automatically")?;
                    r.expect(&format!("{HELLO}\n"))
                },
            ),
            ("Shift+Enter in auto mode leaves the word untouched", |r| {
                r.fresh()?;
                let from = log_len(&r.log);
                type_text(SLIP);
                pause(300);
                tap(VK_RETURN, &[VK_SHIFT]);
                pause(500);
                if log_since(&r.log, from).contains("fixed automatically") {
                    return Err("Shift+Enter triggered an automatic fix".into());
                }
                let got = r.text()?;
                if got == SLIP || got == format!("{SLIP}\n") {
                    Ok(())
                } else {
                    Err(format!("expected {SLIP:?} (or with newline), got {got:?}"))
                }
            }),
            (
                "Shift+Backspace on the next line never crosses Enter",
                |r| {
                    r.fresh()?;
                    type_text(SLIP);
                    r.accept_key(VK_RETURN, "fixed automatically")?;
                    let hwnd = r.window.ok_or("the window is not open")?;
                    english(hwnd)?;
                    pause(200);
                    type_text("ok");
                    pause(300);
                    r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                    r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                    r.expect(&format!("{HELLO}\nok"))
                },
            ),
            (
                "Shift+Backspace right after an auto Enter fix undoes it",
                |r| {
                    r.fresh()?;
                    type_text(SLIP);
                    r.accept_key(VK_RETURN, "fixed automatically")?;
                    r.accept_key_with(VK_BACK, &[VK_SHIFT], "hotkey: erase")?;
                    r.expect(&format!("{SLIP}\n"))
                },
            ),
        ];
        let mut failed = 0;
        for (i, (name, case)) in cases.iter().enumerate() {
            if self.stopped {
                failed += 1;
                println!("  skip  {name}");
                continue;
            }
            match case(self) {
                Ok(()) => println!("  ok    {name}"),
                Err(why) => {
                    failed += 1;
                    let shot = self.dir.join(format!("fail-auto-{}.bmp", i + 1));
                    screenshot(&shot);
                    println!(
                        "  FAIL  {name}: {why}\n        screenshot {}",
                        shot.display()
                    );
                }
            }
        }
        println!(
            "{} of {} passed; PhitPup's log: {}",
            cases.len() as i32 - failed,
            cases.len(),
            self.log.display()
        );
        failed
    }

    /// A page with no text box, as in a game: keys that would be a slip in a
    /// text box show no bubble, and Tab reaches the page.
    fn nofield(&mut self) -> i32 {
        let result = (|| {
            let hwnd = self.window.ok_or("the window is not open")?;
            front(hwnd)?;
            english(hwnd)?;
            pause(300);
            if bubble_visible() {
                return Err("a bubble was shown before anything was typed".to_string());
            }
            let from = log_len(&self.log);
            type_text(SLIP);
            // Longer than the bubble takes to show.
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                if bubble_visible() {
                    return Err("a bubble was shown on a page with no text box".to_string());
                }
                pause(50);
            }
            tap(VK_TAB, &[]);
            pause(500);
            let title = window_text(hwnd);
            if !title.contains("tabs=1 ") && !title.ends_with("tabs=1") {
                return Err(format!(
                    "Tab did not reach the page (title {title:?}); PhitPup logged: {}",
                    log_since(&self.log, from)
                        .lines()
                        .filter(|l| l.contains("bubble") || l.contains("accept"))
                        .collect::<Vec<_>>()
                        .join(" / ")
                ));
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                println!("  ok    No bubble and Tab passes on a page with no text box");
                println!("1 of 1 passed; PhitPup's log: {}", self.log.display());
                0
            }
            Err(why) => {
                let shot = self.dir.join("fail-nofield.bmp");
                screenshot(&shot);
                println!(
                    "  FAIL  No bubble and Tab passes on a page with no text box: {why}
        screenshot {}",
                    shot.display()
                );
                println!("0 of 1 passed; PhitPup's log: {}", self.log.display());
                1
            }
        }
    }
}
