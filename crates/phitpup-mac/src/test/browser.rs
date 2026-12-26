//! A page to type into, in Safari or Chrome. The page itself says what it
//! holds, over the loopback address, so the test does not rest on what the
//! browser tells Accessibility, which PhitPup has to live with.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use super::{command, english, pause};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Safari,
    Chrome,
}

impl Browser {
    pub fn name(self) -> &'static str {
        match self {
            Browser::Safari => "Safari",
            Browser::Chrome => "Chrome",
        }
    }

    fn app(self) -> &'static str {
        match self {
            Browser::Safari => "Safari",
            Browser::Chrome => "Google Chrome",
        }
    }
}

/// What the page last said.
#[derive(Clone, Default)]
struct Said {
    order: u32,
    focus: bool,
    text: String,
}

struct State {
    browser: Option<Browser>,
    /// The kind of box: textarea, input, editable or password.
    kind: &'static str,
    /// Shown on the page, for who watches the video.
    title: &'static str,
    port: u16,
    /// Which page is open; what an older one says does not count.
    page: u32,
    said: Option<Said>,
}

static STATE: Mutex<State> = Mutex::new(State {
    browser: None,
    kind: "textarea",
    title: "",
    port: 0,
    page: 0,
    said: None,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// From here on the test types into this browser.
pub fn choose(browser: Browser, kind: &'static str, title: &'static str) -> Result<(), String> {
    let mut s = state();
    if s.port == 0 {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        s.port = listener.local_addr().map_err(|e| e.to_string())?.port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || answer(stream));
            }
        });
    }
    (s.browser, s.kind, s.title) = (Some(browser), kind, title);
    Ok(())
}

/// Where the test types, for the names of the pictures.
pub fn place() -> Option<String> {
    let s = state();
    (s.browser).map(|b| format!("{}-{}", b.name().to_lowercase(), s.kind))
}

pub fn chosen() -> bool {
    state().browser.is_some()
}

pub fn text() -> Option<String> {
    state().said.as_ref().map(|s| s.text.clone())
}

pub fn focus() -> bool {
    state().said.as_ref().is_some_and(|s| s.focus)
}

pub fn close() {
    for browser in [Browser::Safari, Browser::Chrome] {
        let _ = command("killall", &["-9", browser.app()]);
    }
}

/// Opens the page and waits until its box has the focus.
pub fn fresh() -> Result<(), String> {
    close();
    pause(700);
    let (browser, url) = {
        let mut s = state();
        s.page += 1;
        s.said = None;
        let browser = s.browser.ok_or("no browser chosen")?;
        (browser, format!("http://127.0.0.1:{}/{}", s.port, s.page))
    };
    let opened = match browser {
        Browser::Safari => command("open", &["-F", "-a", browser.app(), &url])?,
        Browser::Chrome => {
            // A new person each time, or it asks about the one before.
            let folder = std::env::temp_dir().join("phitpup-chrome");
            let _ = std::fs::remove_dir_all(&folder);
            let folder = format!("--user-data-dir={}", folder.display());
            let args = [
                "-n",
                "-a",
                browser.app(),
                "--args",
                "--no-first-run",
                "--no-default-browser-check",
                "--use-mock-keychain",
                &folder,
                &url,
            ];
            command("open", &args)?
        }
    };
    if !opened {
        return Err(format!("{} did not open", browser.name()));
    }
    // The first time on a new Mac takes long.
    let ready = (0..160).any(|_| {
        pause(250);
        focus()
    });
    if !ready {
        return Err(match text() {
            Some(_) => "the page has no focus".into(),
            None => "the page did not load".into(),
        });
    }
    english()?;
    // The window is still moving into place.
    pause(500);
    Ok(())
}

fn answer(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Some((line, body)) = request(&stream) else {
        return;
    };
    let mut words = line.split(' ');
    let (method, path) = (words.next(), words.next().unwrap_or_default());
    let page: Option<u32> = path.trim_start_matches('/').parse().ok();
    let reply = match (method, page) {
        (Some("POST"), Some(page)) => {
            hear(page, &body);
            String::new()
        }
        (Some("GET"), Some(_)) => html(),
        _ => String::new(),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
}

/// The first line of a request, and its body.
fn request(stream: &TcpStream) -> Option<(String, String)> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut len = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let line = line.trim().to_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("content-length:") {
            len = n.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body).ok()?;
    Some((first, String::from_utf8_lossy(&body).into_owned()))
}

/// "order focus text", from a page.
fn hear(page: u32, body: &str) {
    let mut parts = body.splitn(3, ' ');
    let (Some(order), Some(focus), Some(text)) = (
        parts.next().and_then(|o| o.parse().ok()),
        parts.next(),
        parts.next(),
    ) else {
        return;
    };
    let mut s = state();
    // Two on their way may change places.
    if page == s.page && s.said.as_ref().is_none_or(|said| said.order < order) {
        s.said = Some(Said {
            order,
            focus: focus == "1",
            // A box with styled text keeps its last space this way.
            text: text.replace('\u{a0}', " "),
        });
    }
}

fn html() -> String {
    let s = state();
    let field = match s.kind {
        "input" => "<input id=b>",
        "password" => "<input id=b type=password>",
        "editable" => "<div id=b contenteditable></div>",
        _ => "<textarea id=b rows=4></textarea>",
    };
    let (browser, title) = (s.browser.map_or("", Browser::name), s.title);
    format!(
        "<!doctype html><html lang=th><meta charset=utf-8><title>{browser}</title>
<style>body{{font:22px system-ui;margin:60px}}h1{{font-size:26px}}
#b{{font:26px system-ui;width:560px;padding:12px;border:2px solid #888;margin:60px 0 30px}}
</style><h1>{browser}: {title}</h1>{field}<p><button>next</button>
<script>
const b = document.getElementById('b');
let n = 0;
b.focus();
setInterval(() => {{
  const text = 'value' in b ? b.value : b.innerText;
  const focus = document.hasFocus() && document.activeElement === b ? 1 : 0;
  fetch(location.pathname, {{method: 'POST', body: `${{++n}} ${{focus}} ${{text}}`}});
}}, 100);
</script>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_open_page_counts_and_in_order() {
        state().page = 7;
        hear(7, "2 1 สวัสดี\u{a0}");
        hear(7, "1 0 l;ylfu");
        hear(6, "9 0 old");
        hear(7, "nonsense");
        assert_eq!(text().as_deref(), Some("สวัสดี "));
        assert!(focus());
        hear(7, "3 0 ");
        assert_eq!(text().as_deref(), Some(""));
        assert!(!focus());
    }
}
