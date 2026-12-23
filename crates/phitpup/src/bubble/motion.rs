//! The bubble's animation: easing, settling on a new word, fading out, and each frame.

use super::*;

pub(super) fn settle() {
    settle_now();
    publish();
}

fn settle_now() {
    let Some(offered) = current() else {
        return hide();
    };
    // Only by a box the person types in: not in a game, on a page with no
    // text box, or wherever the app does not say where its caret is.
    let Some(caret) = typing_caret() else {
        return hide();
    };
    // The app took its time to answer; the word may be gone, and the caret in
    // another field. For another word there is a call of its own on its way.
    match current() {
        None => return hide(),
        Some(now) if now != offered => return,
        Some(_) => {}
    }
    let (typed, word, badge) = offered;
    if underline_on() {
        let asked = Instant::now();
        let rects =
            AUTOMATION.with(|a| a.as_ref().map(|a| a.word_rects(&typed)).unwrap_or_default());
        debug!(
            "underline: the app said where the word is in {} ms ({} lines)",
            asked.elapsed().as_millis(),
            rects.len()
        );
        if !rects.is_empty() {
            let dpi = monitor_of(POINT {
                x: rects[0].left,
                y: rects[0].bottom,
            })
            .1;
            underline::show(&rects, dpi, dark_theme());
            BUBBLE.with_borrow_mut(|b| {
                if let Some(b) = b {
                    fade_out(b);
                }
            });
            return;
        }
    }
    underline::hide();
    show(word, badge, caret)
}

pub(super) fn fade_out(b: &mut Bubble) {
    if !b.visible {
        return;
    }
    b.visible = false;
    b.alpha = b.alpha.towards(0.0, FADE_OUT);
    start_frames(b);
}

pub(super) fn start_frames(b: &Bubble) {
    // SAFETY: our own window.
    unsafe { SetTimer(b.hwnd, FRAME, FRAME_MS, None) };
}

/// Shows the current image at the animated position and opacity. Returns
/// true once the animation has finished.
pub(super) fn frame(b: &mut Bubble) -> bool {
    let now = Instant::now();
    let Some(image) = &b.image else { return true };
    let pos = POINT {
        x: b.x.at(now).round() as i32,
        y: b.y.at(now).round() as i32,
    };
    let size = SIZE {
        cx: image.w,
        cy: image.h,
    };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: (b.alpha.at(now).clamp(0.0, 1.0) * 255.0).round() as u8,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: our window and DC; all pointers are to locals.
    unsafe {
        UpdateLayeredWindow(
            b.hwnd,
            std::ptr::null_mut(),
            &pos,
            &size,
            b.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        )
    };
    let done = b.x.done(now) && b.y.done(now) && b.alpha.done(now);
    if done && !b.visible && b.on_screen {
        // SAFETY: our own window.
        unsafe { ShowWindow(b.hwnd, SW_HIDE) };
        b.on_screen = false;
    }
    done
}
