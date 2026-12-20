// SPDX-License-Identifier: Apache-2.0
pub fn icon(board: &str) -> (&'static str, [&'static str; 5]) {
    let s = board.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if has(&["seeed", "xiao"]) {
        (
            "seeed",
            [
                "  ╭──╮  ╭──╮",
                "  │▐█╰──╯█▌│",
                "  ╰──╮██╭──╯",
                "     ╰──╯",
                "  SEEED XIAO",
            ],
        )
    } else if has(&["arduino", "uno ", "nano", "mega 2560", "mkr"]) {
        (
            "arduino",
            [
                " ╭────╮ ╭────╮",
                " │    ╰─╯    │",
                " │ ─  ╭─╮ +  │",
                " ╰────╯ ╰────╯",
                "    ARDUINO",
            ],
        )
    } else if has(&["teensy", "pjrc"]) {
        (
            "pjrc",
            [
                "  ▐ ▐ ▐ ▐ ▐",
                " ╭─────────╮",
                " │ ▐█████▌ │",
                " ╰─────────╯",
                "  TEENSY 4.x",
            ],
        )
    } else if has(&["stm32", "nucleo", "blue pill", "st-link"]) {
        (
            "stmicroelectronics",
            [" █▀▀▀ █████", " ▀▀▀█   █", " ▄▄▄█   █", "", "   STM32"],
        )
    } else if has(&["pico", "rp2040", "rp2350", "raspberry"]) {
        (
            "raspberry-pi",
            [
                "  ▄▄▄▄▄▄▄▄▄",
                "  ▀█▀▀▀▀█▀▀",
                "   █    █",
                "  ▄█    █▄",
                "  PICO RP2040",
            ],
        )
    } else if has(&["esp32", "esp8266", "espressif"]) {
        (
            "espressif",
            [
                " ╭──────────╮",
                "   ╭──────╮",
                "     ╭──╮",
                "      ██",
                "  ESPRESSIF",
            ],
        )
    } else {
        (
            "other",
            [
                "  ▐ ▐ ▐ ▐ ▐",
                " ╭─────────╮",
                "─│   MCU   │─",
                " ╰─────────╯",
                "  ▐ ▐ ▐ ▐ ▐",
            ],
        )
    }
}
#[test]
fn single_cell_brands() {
    for (board, slug) in [
        ("Arduino Nano ESP32", "arduino"),
        ("XIAO ESP32C6", "seeed"),
        ("ESP32", "espressif"),
        ("Pico W", "raspberry-pi"),
        ("STM32", "stmicroelectronics"),
        ("Teensy", "pjrc"),
        ("custom", "other"),
    ] {
        let (brand, rows) = icon(board);
        assert_eq!(brand, slug);
        assert!(rows.iter().all(|r| {
            unicode_width::UnicodeWidthStr::width(*r) <= 16
                && r.chars()
                    .all(|c| unicode_width::UnicodeWidthChar::width(c) == Some(1))
        }));
    }
}
