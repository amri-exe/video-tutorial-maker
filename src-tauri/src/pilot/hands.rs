//! "Tangan" pilot: menjalankan satu aksi lewat mouse dan keyboard dengan
//! gerakan halus. Tanda henti dicek sebelum setiap gerakan dan ketukan.

use crate::settings::MouseSpeed;

use super::action::{
    Action, Key, MouseButton, Point, KEY_REPEAT_MAX, SCROLL_MAX, TYPE_MAX_CHARS, WAIT_MAX_MS,
};
use super::geometry::{mouse_path, Scale, PATH_TICK_MS};
use super::safety::{in_stop_corner, StopFlag, CORNER_KEEP_OUT_PX};

/// Pintu ke sistem operasi. Di Windows diisi `SendInput`; di tes diisi pencatat.
/// Semua koordinat di sini dalam piksel layar asli.
pub trait InputBackend: Send {
    fn cursor(&mut self) -> Result<Point, String>;
    fn move_to(&mut self, point: Point) -> Result<(), String>;
    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String>;
    /// Satu "klik" roda. `dy` positif = ke bawah, `dx` positif = ke kanan.
    fn wheel(&mut self, dx: i32, dy: i32) -> Result<(), String>;
    fn key(&mut self, key: Key, down: bool) -> Result<(), String>;
    /// Mengetik satu huruf apa pun (termasuk huruf non-Inggris).
    fn character(&mut self, character: char) -> Result<(), String>;
}

pub trait Sleeper: Send {
    fn sleep_ms(&self, ms: u64);
}

pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandError {
    /// Henti darurat. Bukan kegagalan aksi.
    Stopped,
    Failed(String),
}

impl From<String> for HandError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

pub type HandResult<T> = Result<T, HandError>;

const PRE_CLICK_MS: u64 = 140;
const CLICK_HOLD_MS: u64 = 45;
const MULTI_CLICK_GAP_MS: u64 = 90;
const KEY_HOLD_MS: u64 = 35;
const WHEEL_GAP_MS: u64 = 35;
const SLEEP_SLICE_MS: u64 = 20;

pub struct Hands {
    backend: Box<dyn InputBackend>,
    sleeper: Box<dyn Sleeper>,
    stop: StopFlag,
    mouse_speed: MouseSpeed,
    typing_cps: u32,
    held_keys: Vec<Key>,
    held_buttons: Vec<MouseButton>,
}

impl Hands {
    pub fn new(
        backend: Box<dyn InputBackend>,
        sleeper: Box<dyn Sleeper>,
        stop: StopFlag,
        mouse_speed: MouseSpeed,
        typing_cps: u32,
    ) -> Self {
        Self {
            backend,
            sleeper,
            stop,
            mouse_speed,
            typing_cps: typing_cps.max(1),
            held_keys: Vec::new(),
            held_buttons: Vec::new(),
        }
    }

    /// Menjalankan satu aksi. Aksi yang hanya membaca (`CursorPosition`)
    /// mengembalikan teks untuk AI.
    pub fn perform(&mut self, action: &Action, scale: &Scale) -> HandResult<Option<String>> {
        let result = self.perform_inner(action, scale);
        if result.is_err() {
            // Apa pun yang terjadi, jangan tinggalkan tombol tertekan.
            self.release_all();
        }
        result
    }

    fn perform_inner(&mut self, action: &Action, scale: &Scale) -> HandResult<Option<String>> {
        self.guard()?;
        match action {
            Action::Screenshot => {}
            Action::CursorPosition => {
                let at = scale.to_image(self.backend.cursor()?);
                return Ok(Some(format!("X={}, Y={}", at.x, at.y)));
            }
            Action::Move(point) => self.glide_to(scale.to_screen(*point))?,
            Action::Click {
                at,
                button,
                count,
                modifiers,
            } => {
                if let Some(point) = at {
                    self.glide_to(scale.to_screen(*point))?;
                }
                self.pause(PRE_CLICK_MS)?;
                for key in modifiers {
                    self.key(*key, true)?;
                }
                for index in 0..(*count).clamp(1, 3) {
                    if index > 0 {
                        self.pause(MULTI_CLICK_GAP_MS)?;
                    }
                    self.button(*button, true)?;
                    self.pause(CLICK_HOLD_MS)?;
                    self.button(*button, false)?;
                }
                for key in modifiers.iter().rev() {
                    self.key(*key, false)?;
                }
            }
            Action::Drag(path) => {
                let (first, rest) = path
                    .split_first()
                    .filter(|(_, rest)| !rest.is_empty())
                    .ok_or_else(|| "drag needs at least two points".to_string())?;
                self.glide_to(scale.to_screen(*first))?;
                self.pause(PRE_CLICK_MS)?;
                self.button(MouseButton::Left, true)?;
                self.pause(CLICK_HOLD_MS)?;
                for point in rest {
                    self.glide_to(scale.to_screen(*point))?;
                }
                self.pause(CLICK_HOLD_MS)?;
                self.button(MouseButton::Left, false)?;
            }
            Action::Scroll { at, dx, dy } => {
                if let Some(point) = at {
                    self.glide_to(scale.to_screen(*point))?;
                }
                let dx = (*dx).clamp(-SCROLL_MAX, SCROLL_MAX);
                let dy = (*dy).clamp(-SCROLL_MAX, SCROLL_MAX);
                for _ in 0..dy.abs() {
                    self.guard()?;
                    self.backend.wheel(0, dy.signum())?;
                    self.pause(WHEEL_GAP_MS)?;
                }
                for _ in 0..dx.abs() {
                    self.guard()?;
                    self.backend.wheel(dx.signum(), 0)?;
                    self.pause(WHEEL_GAP_MS)?;
                }
            }
            Action::Type(text) => {
                if text.chars().count() > TYPE_MAX_CHARS {
                    return Err(HandError::Failed("text too long".into()));
                }
                let delay = 1000 / u64::from(self.typing_cps);
                for character in text.chars() {
                    self.guard()?;
                    match character {
                        '\r' => continue,
                        '\n' => self.tap(Key::ENTER)?,
                        '\t' => self.tap(Key::TAB)?,
                        other => self.backend.character(other)?,
                    }
                    self.pause(delay)?;
                }
            }
            Action::Keys { combo, repeat } => {
                for _ in 0..(*repeat).clamp(1, KEY_REPEAT_MAX) {
                    for key in combo {
                        self.key(*key, true)?;
                    }
                    self.pause(KEY_HOLD_MS)?;
                    for key in combo.iter().rev() {
                        self.key(*key, false)?;
                    }
                    self.pause(KEY_HOLD_MS)?;
                }
            }
            Action::Wait { ms } => self.pause((*ms).min(WAIT_MAX_MS))?,
        }
        Ok(None)
    }

    /// Melepas semua tombol yang masih ditekan pilot. Dipanggil saat berhenti,
    /// jeda, atau galat. Tidak mengecek tanda henti.
    pub fn release_all(&mut self) {
        for key in std::mem::take(&mut self.held_keys).into_iter().rev() {
            let _ = self.backend.key(key, false);
        }
        for button in std::mem::take(&mut self.held_buttons) {
            let _ = self.backend.button(button, false);
        }
    }

    /// Berhenti bila tanda henti menyala atau pengguna mendorong mouse ke pojok kiri atas.
    fn guard(&mut self) -> HandResult<()> {
        if self.stop.is_stopped() {
            return Err(HandError::Stopped);
        }
        let cursor = self.backend.cursor()?;
        if in_stop_corner(cursor.x, cursor.y) {
            self.stop.stop();
            return Err(HandError::Stopped);
        }
        Ok(())
    }

    fn pause(&mut self, ms: u64) -> HandResult<()> {
        let mut left = ms;
        while left > 0 {
            if self.stop.is_stopped() {
                return Err(HandError::Stopped);
            }
            let slice = left.min(SLEEP_SLICE_MS);
            self.sleeper.sleep_ms(slice);
            left -= slice;
        }
        Ok(())
    }

    fn glide_to(&mut self, target: Point) -> HandResult<()> {
        // Pilot tidak boleh menaruh kursor di pojok henti darurat.
        let target = if target.x < CORNER_KEEP_OUT_PX && target.y < CORNER_KEEP_OUT_PX {
            Point::new(CORNER_KEEP_OUT_PX, CORNER_KEEP_OUT_PX)
        } else {
            target
        };
        let from = self.backend.cursor()?;
        for point in mouse_path(from, target, self.mouse_speed) {
            self.guard()?;
            self.backend.move_to(point)?;
            self.sleeper.sleep_ms(PATH_TICK_MS);
        }
        Ok(())
    }

    fn key(&mut self, key: Key, down: bool) -> HandResult<()> {
        if down {
            self.guard()?;
            self.backend.key(key, true)?;
            self.held_keys.push(key);
        } else {
            self.backend.key(key, false)?;
            self.held_keys.retain(|held| *held != key);
        }
        Ok(())
    }

    fn tap(&mut self, key: Key) -> HandResult<()> {
        self.key(key, true)?;
        self.key(key, false)
    }

    fn button(&mut self, button: MouseButton, down: bool) -> HandResult<()> {
        if down {
            self.guard()?;
            self.backend.button(button, true)?;
            self.held_buttons.push(button);
        } else {
            self.backend.button(button, false)?;
            self.held_buttons.retain(|held| *held != button);
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    pub enum Event {
        Move(Point),
        Button(MouseButton, bool),
        Wheel(i32, i32),
        Key(Key, bool),
        Char(char),
    }

    #[derive(Default)]
    pub struct Shared {
        pub events: Vec<Event>,
        pub cursor: Option<Point>,
        /// Setelah sekian kejadian, kursor "didorong pengguna" ke pojok.
        pub corner_after: Option<usize>,
        /// Setelah sekian kejadian, tanda henti dinyalakan.
        pub stop_after: Option<(usize, StopFlag)>,
    }

    #[derive(Clone, Default)]
    pub struct FakeInput(pub Arc<Mutex<Shared>>);

    impl FakeInput {
        pub fn events(&self) -> Vec<Event> {
            self.0.lock().unwrap().events.clone()
        }

        fn record(&self, event: Event) {
            let mut shared = self.0.lock().unwrap();
            if let Event::Move(point) = event {
                shared.cursor = Some(point);
            }
            shared.events.push(event);
            let count = shared.events.len();
            if shared.corner_after == Some(count) {
                shared.cursor = Some(Point::new(0, 0));
            }
            if let Some((after, flag)) = &shared.stop_after {
                if *after == count {
                    flag.stop();
                }
            }
        }
    }

    impl InputBackend for FakeInput {
        fn cursor(&mut self) -> Result<Point, String> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .cursor
                .unwrap_or(Point::new(400, 300)))
        }
        fn move_to(&mut self, point: Point) -> Result<(), String> {
            self.record(Event::Move(point));
            Ok(())
        }
        fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String> {
            self.record(Event::Button(button, down));
            Ok(())
        }
        fn wheel(&mut self, dx: i32, dy: i32) -> Result<(), String> {
            self.record(Event::Wheel(dx, dy));
            Ok(())
        }
        fn key(&mut self, key: Key, down: bool) -> Result<(), String> {
            self.record(Event::Key(key, down));
            Ok(())
        }
        fn character(&mut self, character: char) -> Result<(), String> {
            self.record(Event::Char(character));
            Ok(())
        }
    }

    pub struct NoSleep;

    impl Sleeper for NoSleep {
        fn sleep_ms(&self, _ms: u64) {}
    }

    pub fn hands(input: &FakeInput, stop: &StopFlag) -> Hands {
        Hands::new(
            Box::new(input.clone()),
            Box::new(NoSleep),
            stop.clone(),
            MouseSpeed::Fast,
            10,
        )
    }

    pub fn scale() -> Scale {
        Scale::fit(1280, 720, 1280)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    fn without_moves(events: Vec<Event>) -> Vec<Event> {
        events
            .into_iter()
            .filter(|event| !matches!(event, Event::Move(_)))
            .collect()
    }

    #[test]
    fn click_moves_first_then_presses_with_modifiers() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        let action = Action::Click {
            at: Some(Point::new(900, 500)),
            button: MouseButton::Left,
            count: 2,
            modifiers: vec![Key::CTRL],
        };
        assert_eq!(hands.perform(&action, &scale()), Ok(None));

        let events = input.events();
        let last_move = events
            .iter()
            .rposition(|event| matches!(event, Event::Move(_)))
            .unwrap();
        assert_eq!(events[last_move], Event::Move(Point::new(900, 500)));
        assert!(last_move > 3, "mouse harus meluncur, bukan meloncat");
        assert_eq!(
            without_moves(events),
            vec![
                Event::Key(Key::CTRL, true),
                Event::Button(MouseButton::Left, true),
                Event::Button(MouseButton::Left, false),
                Event::Button(MouseButton::Left, true),
                Event::Button(MouseButton::Left, false),
                Event::Key(Key::CTRL, false),
            ]
        );
    }

    #[test]
    fn coordinates_are_scaled_to_the_real_screen() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        let scale = Scale::fit(2560, 1440, 1280);
        hands
            .perform(&Action::Move(Point::new(640, 360)), &scale)
            .unwrap();
        assert_eq!(
            *input.events().last().unwrap(),
            Event::Move(Point::new(1281, 721))
        );
    }

    #[test]
    fn typing_sends_characters_and_special_keys() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        hands
            .perform(&Action::Type("hé\n\tx".into()), &scale())
            .unwrap();
        assert_eq!(
            input.events(),
            vec![
                Event::Char('h'),
                Event::Char('é'),
                Event::Key(Key::ENTER, true),
                Event::Key(Key::ENTER, false),
                Event::Key(Key::TAB, true),
                Event::Key(Key::TAB, false),
                Event::Char('x'),
            ]
        );
    }

    #[test]
    fn stop_flag_halts_typing_midway() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        input.0.lock().unwrap().stop_after = Some((3, stop.clone()));
        let mut hands = hands(&input, &stop);
        let result = hands.perform(&Action::Type("abcdefgh".into()), &scale());
        assert_eq!(result, Err(HandError::Stopped));
        assert_eq!(input.events().len(), 3);
    }

    #[test]
    fn stop_releases_held_keys_and_buttons() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        // Berhenti tepat setelah Ctrl dan Shift ditekan.
        input.0.lock().unwrap().stop_after = Some((2, stop.clone()));
        let mut hands = hands(&input, &stop);
        let action = Action::Keys {
            combo: vec![Key::CTRL, Key::SHIFT, Key(0x53)],
            repeat: 1,
        };
        assert_eq!(hands.perform(&action, &scale()), Err(HandError::Stopped));
        assert_eq!(
            input.events(),
            vec![
                Event::Key(Key::CTRL, true),
                Event::Key(Key::SHIFT, true),
                Event::Key(Key::SHIFT, false),
                Event::Key(Key::CTRL, false),
            ]
        );
    }

    #[test]
    fn mouse_in_top_left_corner_stops_the_pilot() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        input.0.lock().unwrap().corner_after = Some(2);
        let mut hands = hands(&input, &stop);
        let result = hands.perform(&Action::Move(Point::new(1000, 600)), &scale());
        assert_eq!(result, Err(HandError::Stopped));
        assert!(stop.is_stopped());
        assert_eq!(input.events().len(), 2);
    }

    #[test]
    fn pilot_never_parks_in_the_stop_corner() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        hands
            .perform(&Action::Move(Point::new(0, 0)), &scale())
            .unwrap();
        assert_eq!(
            *input.events().last().unwrap(),
            Event::Move(Point::new(CORNER_KEEP_OUT_PX, CORNER_KEEP_OUT_PX))
        );
        assert!(!stop.is_stopped());
        // Langkah berikutnya tetap jalan.
        assert!(hands
            .perform(&Action::Move(Point::new(50, 50)), &scale())
            .is_ok());
    }

    #[test]
    fn drag_holds_the_button_across_the_path() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        let action = Action::Drag(vec![Point::new(100, 100), Point::new(300, 100)]);
        hands.perform(&action, &scale()).unwrap();
        let events = input.events();
        let down = events
            .iter()
            .position(|e| *e == Event::Button(MouseButton::Left, true))
            .unwrap();
        let up = events
            .iter()
            .position(|e| *e == Event::Button(MouseButton::Left, false))
            .unwrap();
        assert_eq!(events[down - 1], Event::Move(Point::new(100, 100)));
        assert_eq!(events[up - 1], Event::Move(Point::new(300, 100)));
        assert!(up > down + 2);
        assert!(hands
            .perform(&Action::Drag(vec![Point::new(1, 1)]), &scale())
            .is_err());
    }

    #[test]
    fn scroll_and_limits() {
        let input = FakeInput::default();
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        hands
            .perform(
                &Action::Scroll {
                    at: None,
                    dx: 0,
                    dy: -2,
                },
                &scale(),
            )
            .unwrap();
        assert_eq!(
            input.events(),
            vec![Event::Wheel(0, -1), Event::Wheel(0, -1)]
        );

        let long = "x".repeat(TYPE_MAX_CHARS + 1);
        assert!(matches!(
            hands.perform(&Action::Type(long), &scale()),
            Err(HandError::Failed(_))
        ));
    }

    #[test]
    fn cursor_position_is_reported_in_image_space() {
        let input = FakeInput::default();
        input.0.lock().unwrap().cursor = Some(Point::new(1280, 720));
        let stop = StopFlag::new();
        let mut hands = hands(&input, &stop);
        let scale = Scale::fit(2560, 1440, 1280);
        assert_eq!(
            hands.perform(&Action::CursorPosition, &scale),
            Ok(Some("X=640, Y=360".into()))
        );
    }
}
