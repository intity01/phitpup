//! `cargo xtask demo words`: plays every scene through PhitPup's own
//! detector, offline, before anything is recorded. Each `Offer` must be the
//! fix the detector really makes, and the text at the end must be the
//! scene's `text`. A bubble the scene does not wait for is listed, so no
//! take holds a surprise.

use super::scenes::{Board, Press, SCENES, Scene, Step};
use phitpup_core::model::Lang;
use phitpup_core::{Converter, Detector, Fixer, Layout, Suggestion};

/// The keys (as typed on a US keyboard) that make `text`: Thai letters
/// through Kedmanee, everything else as it is.
pub fn us_keys(text: &str) -> String {
    let to_us = Converter::new(&Layout::kedmanee(), &Layout::us_qwerty());
    text.chars()
        .map(|c| {
            if phitpup_core::thai::is_thai(c) {
                to_us.convert_char(c)
            } else {
                c
            }
        })
        .collect()
}

struct Sim {
    det: Detector,
    to_thai: Converter,
    fixer: Fixer,
    board: Board,
    caps: bool,
    field: String,
    offer: Option<Suggestion>,
    notes: Vec<String>,
}

impl Sim {
    fn new() -> Self {
        let mut fixer = Fixer::new();
        (fixer.spelling, fixer.typos, fixer.slips) = (true, true, true);
        Self {
            det: Detector::new(&Layout::us_qwerty(), &Layout::kedmanee()),
            to_thai: Converter::new(&Layout::us_qwerty(), &Layout::kedmanee()),
            fixer,
            board: Board::Us,
            caps: false,
            field: String::new(),
            offer: None,
            notes: Vec::new(),
        }
    }

    /// What one key gives on the current layout.
    fn glyph(&self, key: char) -> char {
        match self.board {
            Board::Thai => self.to_thai.convert_char(key),
            Board::Us if self.caps && key.is_ascii_alphabetic() => {
                if key.is_ascii_lowercase() {
                    key.to_ascii_uppercase()
                } else {
                    key.to_ascii_lowercase()
                }
            }
            Board::Us => key,
        }
    }

    fn type_keys(&mut self, text: &str) {
        for key in us_keys(text).chars() {
            if key == ' ' {
                self.passing_bubble();
            }
            let c = self.glyph(key);
            self.fixer.typed(&c.to_string());
            self.field.push(c);
        }
    }

    fn passing_bubble(&mut self) {
        if let Some(s) = self.fixer.suggestion(&self.det, &[]) {
            self.notes.push(format!(
                "a bubble shows for {:?} ({:?}) and is not taken",
                s.word, s.edit.insert
            ));
        }
    }

    fn apply(&mut self, delete: usize, insert: &str, switch_to: Lang) {
        for _ in 0..delete {
            self.field.pop();
        }
        self.field.push_str(insert);
        self.board = match switch_to {
            Lang::Thai => Board::Thai,
            Lang::English => Board::Us,
        };
    }

    fn step(&mut self, scene: &Scene, i: usize, step: Step) -> Result<(), String> {
        match step {
            Step::Layout(b) => self.board = b,
            Step::Keys(t) => {
                self.type_keys(t);
                let next = scene.steps.get(i + 1);
                if !matches!(next, Some(Step::Offer(_))) {
                    self.passing_bubble();
                }
            }
            Step::Offer(want) => {
                let s = self
                    .fixer
                    .suggestion(&self.det, &[])
                    .ok_or_else(|| format!("no bubble where {want:?} is wanted"))?;
                if s.edit.insert != want {
                    return Err(format!(
                        "the bubble offers {:?}, not {want:?}",
                        s.edit.insert
                    ));
                }
                self.offer = Some(s);
            }
            Step::Press(Press::Tab) => {
                let s = self.offer.take().ok_or("Tab with no bubble")?;
                let e = self
                    .fixer
                    .accept(&s)
                    .ok_or("the fix could not be applied")?;
                self.apply(e.delete(), &e.insert, e.switch_to);
            }
            Step::Press(Press::Space) if scene.mode == "auto" => {
                match self.fixer.auto(&self.det, " ", |_| false, &[]) {
                    Some(e) => {
                        self.apply(e.delete(), &e.insert, e.switch_to);
                        self.offer = None;
                        self.notes.push(format!("fixed on Space: {:?}", e.insert));
                    }
                    None => {
                        self.notes.push("Space fixed nothing".into());
                        self.field.push(' ');
                    }
                }
            }
            Step::Press(Press::Space) => self.type_keys(" "),
            Step::Stamp => {
                if !self
                    .notes
                    .last()
                    .is_some_and(|n| n.starts_with("fixed on Space"))
                {
                    return Err("the stamp is wanted but Space fixed nothing".into());
                }
            }
            Step::Press(Press::Enter) => {
                self.fixer.typed("\n");
                self.field.push_str("\r\n");
            }
            Step::Press(Press::Hotkey) => {
                let e = self
                    .fixer
                    .hotkey(&self.det)
                    .ok_or("the hotkey would fix nothing")?;
                self.apply(e.delete(), &e.insert, e.switch_to);
            }
            Step::Press(Press::Caps) => self.caps = !self.caps,
            Step::Hold(_) | Step::Tray | Step::MenuRow(_) | Step::Click => {}
        }
        Ok(())
    }
}

/// Plays one scene; the notes on success, or why it fails.
pub fn play(scene: &Scene) -> Result<Vec<String>, String> {
    let mut sim = Sim::new();
    for (i, &step) in scene.steps.iter().enumerate() {
        sim.step(scene, i, step)
            .map_err(|e| format!("step {i} {step:?}: {e}"))?;
    }
    if sim.field != scene.text {
        return Err(format!("ends with {:?}, not {:?}", sim.field, scene.text));
    }
    Ok(sim.notes)
}

/// Checks every scene; exit code 1 if one fails.
pub fn check() -> i32 {
    let mut bad = 0;
    for scene in SCENES {
        match play(scene) {
            Ok(notes) => {
                println!("ok    {}", scene.name);
                for n in notes {
                    println!("        {n}");
                }
            }
            Err(e) => {
                bad += 1;
                println!("FAIL  {}: {e}", scene.name);
            }
        }
    }
    i32::from(bad > 0)
}
