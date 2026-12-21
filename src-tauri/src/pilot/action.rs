//! Daftar aksi bersama. Balasan Claude dan OpenAI sama-sama diterjemahkan ke
//! bentuk ini, jadi "tangan" hanya mengenal satu bahasa.
//!
//! Koordinat di sini masih dalam ukuran screenshot yang dikirim ke AI. Mesin
//! pilot yang mengalikannya balik ke ukuran layar asli.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Kode tombol virtual Windows (virtual-key code).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key(pub u16);

impl Key {
    pub const BACKSPACE: Key = Key(0x08);
    pub const TAB: Key = Key(0x09);
    pub const ENTER: Key = Key(0x0D);
    pub const SHIFT: Key = Key(0x10);
    pub const CTRL: Key = Key(0x11);
    pub const ALT: Key = Key(0x12);
    pub const ESCAPE: Key = Key(0x1B);
    pub const WIN: Key = Key(0x5B);
    pub const F8: Key = Key(0x77);
    pub const F9: Key = Key(0x78);
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Screenshot,
    CursorPosition,
    Move(Point),
    Click {
        at: Option<Point>,
        button: MouseButton,
        count: u8,
        modifiers: Vec<Key>,
    },
    /// Tekan di titik pertama, seret lewat titik berikutnya, lepas di titik terakhir.
    Drag(Vec<Point>),
    /// `dx`/`dy` dalam "klik" roda. `dy` positif berarti ke bawah.
    Scroll {
        at: Option<Point>,
        dx: i32,
        dy: i32,
    },
    Type(String),
    Keys {
        combo: Vec<Key>,
        repeat: u32,
    },
    Wait {
        ms: u64,
    },
}

/// Batas supaya satu aksi tidak bisa menahan pilot terlalu lama.
pub const WAIT_MAX_MS: u64 = 10_000;
pub const TYPE_MAX_CHARS: usize = 2_000;
pub const KEY_REPEAT_MAX: u32 = 30;
pub const SCROLL_MAX: i32 = 30;

/// Menerjemahkan satu nama tombol (gaya Claude `Return`, `ctrl`, `Page_Down`
/// atau gaya OpenAI `ENTER`, `CTRL`, `ARROWLEFT`) menjadi kode tombol.
pub fn parse_key(name: &str) -> Option<Key> {
    let lower = name.trim().to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| *c != '_' && *c != ' ').collect();
    let code = match compact.as_str() {
        "ctrl" | "control" | "controll" | "controlr" => 0x11,
        "shift" | "shiftl" | "shiftr" => 0x10,
        "alt" | "altl" | "altr" | "option" => 0x12,
        "super" | "superl" | "superr" | "win" | "windows" | "cmd" | "command" | "meta" => 0x5B,
        "return" | "enter" | "kpenter" => 0x0D,
        "tab" => 0x09,
        "escape" | "esc" => 0x1B,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "prior" => 0x21,
        "pagedown" | "next" => 0x22,
        "left" | "arrowleft" => 0x25,
        "up" | "arrowup" => 0x26,
        "right" | "arrowright" => 0x27,
        "down" | "arrowdown" => 0x28,
        "capslock" => 0x14,
        "printscreen" | "print" => 0x2C,
        "minus" | "-" => 0xBD,
        "plus" | "equal" | "=" | "+" => 0xBB,
        "comma" | "," => 0xBC,
        "period" | "." => 0xBE,
        "slash" | "/" => 0xBF,
        "semicolon" | ";" => 0xBA,
        "apostrophe" | "quote" | "'" => 0xDE,
        "bracketleft" | "[" => 0xDB,
        "bracketright" | "]" => 0xDD,
        "backslash" | "\\" => 0xDC,
        "grave" | "`" => 0xC0,
        other => {
            if let Some(number) = other.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
                if (1..=24).contains(&number) {
                    return Some(Key(0x70 + number - 1));
                }
            }
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
                _ => return None,
            }
        }
    };
    Some(Key(code))
}

/// Memecah kombinasi seperti `ctrl+shift+s`. Mengembalikan nama yang tidak
/// dikenal sebagai galat, supaya AI diberi tahu.
pub fn parse_combo(text: &str) -> Result<Vec<Key>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty key".into());
    }
    // `ctrl++` berarti Ctrl dan tombol plus.
    let normalized = text.replace("++", "+plus");
    let normalized = if normalized == "+" {
        "plus".to_string()
    } else {
        normalized
    };
    normalized
        .split('+')
        .map(|part| parse_key(part).ok_or_else(|| format!("unknown key: {part}")))
        .collect()
}

pub fn parse_keys<S: AsRef<str>>(names: &[S]) -> Result<Vec<Key>, String> {
    if names.is_empty() {
        return Err("empty key".into());
    }
    names
        .iter()
        .map(|name| {
            parse_key(name.as_ref()).ok_or_else(|| format!("unknown key: {}", name.as_ref()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_naming_styles() {
        assert_eq!(parse_key("Return"), Some(Key::ENTER));
        assert_eq!(parse_key("ENTER"), Some(Key::ENTER));
        assert_eq!(parse_key("Page_Down"), Some(Key(0x22)));
        assert_eq!(parse_key("ARROWLEFT"), Some(Key(0x25)));
        assert_eq!(parse_key("a"), Some(Key(0x41)));
        assert_eq!(parse_key("7"), Some(Key(0x37)));
        assert_eq!(parse_key("F8"), Some(Key::F8));
        assert_eq!(parse_key("f25"), None);
        assert_eq!(parse_key("hyper"), None);
        assert_eq!(parse_key("é"), None);
    }

    #[test]
    fn parses_combos() {
        assert_eq!(parse_combo("ctrl+s").unwrap(), vec![Key::CTRL, Key(0x53)]);
        assert_eq!(
            parse_combo("ctrl+shift+Escape").unwrap(),
            vec![Key::CTRL, Key::SHIFT, Key::ESCAPE]
        );
        assert_eq!(parse_combo("ctrl++").unwrap(), vec![Key::CTRL, Key(0xBB)]);
        assert_eq!(parse_combo("+").unwrap(), vec![Key(0xBB)]);
        assert!(parse_combo("ctrl+nope").is_err());
        assert!(parse_combo("  ").is_err());
        assert_eq!(
            parse_keys(&["CTRL", "C"]).unwrap(),
            vec![Key::CTRL, Key(0x43)]
        );
        assert!(parse_keys::<&str>(&[]).is_err());
    }
}
