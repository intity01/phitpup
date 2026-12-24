//! Which apps PhitPup stays out of. Apps are kept by their bundle
//! identifier, such as "com.apple.TextEdit".

use phitpup_core::config::Config;

use crate::keys::Gate;

/// Fully off: they handle secrets, or the keys go to another computer.
const OFF: &[&str] = &[
    "com.apple.passwords",
    "com.apple.keychainaccess",
    "com.apple.securityagent",
    "com.apple.loginwindow",
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "org.keepassxc.keepassxc",
    "com.bitwarden.desktop",
    "in.sinew.enpass-desktop",
    "com.apple.screensharing",
    "com.microsoft.rdc.macos",
    "com.philandro.anydesk",
    "com.teamviewer.teamviewer",
    "com.carriez.rustdesk",
    "com.realvnc.vncviewer",
    "com.vmware.fusion",
    "com.parallels.desktop.console",
    "org.virtualbox.app.virtualboxvm",
    "com.utmapp.utm",
];

/// Bubble off: typing here is mostly commands and code.
const QUIET: &[&str] = &[
    "com.apple.terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "dev.warp.warp-stable",
    "com.github.wez.wezterm",
    "org.alacritty",
    "net.kovidgoyal.kitty",
    "com.microsoft.vscode",
    "com.microsoft.vscodeinsiders",
    "com.exafunction.windsurf",
    "com.google.antigravity",
    "com.google.android.studio",
    "dev.zed.zed",
    "com.apple.dt.xcode",
    "com.sublimetext.4",
];

pub fn gate(c: &Config, id: &str, game: bool) -> Gate {
    let id = id.to_lowercase();
    let named = |list: &[String]| list.iter().any(|a| a.to_lowercase() == id);
    if named(&c.off_apps) || OFF.contains(&&*id) || game && c.off_in_fullscreen {
        Gate::Off
    } else if named(&c.bubble_apps) {
        Gate::On
    } else if named(&c.quiet_apps) || QUIET.contains(&&*id) || id.starts_with("com.jetbrains.") {
        Gate::Quiet
    } else {
        Gate::On
    }
}

/// Puts `id` in the list for `gate`, and out of the others. In lower case,
/// as the settings file gives it back.
pub fn put(c: &mut Config, id: &str, gate: Gate) {
    let id = id.to_lowercase();
    for list in [&mut c.off_apps, &mut c.quiet_apps, &mut c.bubble_apps] {
        list.retain(|a| a.to_lowercase() != id);
    }
    match gate {
        Gate::Off => c.off_apps.push(id),
        Gate::Quiet => c.quiet_apps.push(id),
        Gate::On => {}
    }
}

/// Whether the person turned PhitPup off in the app.
pub fn is_off(c: &Config, id: &str) -> bool {
    let id = id.to_lowercase();
    c.off_apps.iter().any(|a| a.to_lowercase() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_choice_and_the_lists() {
        let mut c = Config::default();
        assert_eq!(gate(&c, "com.apple.TextEdit", false), Gate::On);
        assert_eq!(gate(&c, "com.apple.Terminal", false), Gate::Quiet);
        assert_eq!(gate(&c, "com.apple.Passwords", false), Gate::Off);
        assert_eq!(gate(&c, "com.example.game", true), Gate::Off);
        put(&mut c, "com.apple.TextEdit", Gate::Quiet);
        put(&mut c, "com.apple.TextEdit", Gate::Off);
        assert_eq!(gate(&c, "com.apple.TextEdit", false), Gate::Off);
        assert!(c.quiet_apps.is_empty());
        assert!(is_off(&c, "com.apple.TextEdit"));
        put(&mut c, "com.apple.TextEdit", Gate::On);
        assert_eq!(gate(&c, "com.apple.TextEdit", false), Gate::On);
        c.off_in_fullscreen = false;
        assert_eq!(gate(&c, "com.example.game", true), Gate::On);
    }
}
