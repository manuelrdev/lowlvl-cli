// SPDX-License-Identifier: Apache-2.0
fn detect(get: impl Fn(&str) -> Option<String>) -> String {
    for (key, name) in [
        ("SSH_CONNECTION", "SSH"),
        ("TMUX", "tmux"),
        ("GHOSTTY_RESOURCES_DIR", "Ghostty"),
        ("KITTY_WINDOW_ID", "Kitty"),
        ("ITERM_SESSION_ID", "iTerm2"),
        ("WEZTERM_EXECUTABLE", "WezTerm"),
        ("ALACRITTY_SOCKET", "Alacritty"),
        ("WT_SESSION", "Windows Terminal"),
    ] {
        if get(key).is_some() {
            return name.into();
        }
    }
    get("TERM_PROGRAM")
        .or_else(|| get("TERM"))
        .unwrap_or_else(|| "unknown".into())
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect()
}
pub fn name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| detect(|k| std::env::var(k).ok()))
}
#[test]
fn ghostty() {
    assert_eq!(
        detect(|k| (k == "GHOSTTY_RESOURCES_DIR").then(String::new)),
        "Ghostty"
    );
    assert_eq!(
        detect(|k| (k == "TERM_PROGRAM").then(|| "ghostty".into())),
        "ghostty"
    );
}
