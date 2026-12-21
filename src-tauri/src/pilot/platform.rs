//! Pintu ke Windows: screenshot monitor utama, `SendInput`, dan baca tombol.
//! Di sistem lain Mode Otomatis tidak tersedia.

use crate::error::AppResult;

use super::action::{Key, Point};
use super::hands::InputBackend;
use super::screen::Screen;

pub struct Devices {
    pub screen: Box<dyn Screen>,
    pub input: Box<dyn InputBackend>,
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use crate::error::{AppError, ErrorCode};

    pub fn devices() -> AppResult<Devices> {
        Err(AppError::new(ErrorCode::PilotUnsupported))
    }

    pub fn key_down(_key: Key) -> bool {
        false
    }

    pub fn cursor() -> Option<Point> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
        KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DrawIconEx, GetCursorInfo, GetCursorPos, GetSystemMetrics, CURSORINFO, CURSOR_SHOWING,
        DI_NORMAL, SM_CXSCREEN, SM_CYSCREEN,
    };

    use super::*;
    use crate::error::{AppError, ErrorCode};
    use crate::pilot::action::MouseButton;
    use crate::pilot::screen::{encode_bgra, Capture};

    const WHEEL_DELTA: i32 = 120;

    fn screen_size() -> (i32, i32) {
        // Aplikasi sadar DPI per monitor, jadi ini ukuran piksel asli monitor utama.
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
    }

    pub fn devices() -> AppResult<Devices> {
        Ok(Devices {
            screen: Box::new(GdiScreen),
            input: Box::new(SendInputBackend),
        })
    }

    pub fn key_down(key: Key) -> bool {
        unsafe { (GetAsyncKeyState(i32::from(key.0)) as u16 & 0x8000) != 0 }
    }

    pub fn cursor() -> Option<Point> {
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point) }.ok()?;
        Some(Point::new(point.x, point.y))
    }

    struct GdiScreen;

    impl Screen for GdiScreen {
        fn capture(&mut self) -> AppResult<Capture> {
            let failed = || AppError::with_detail(ErrorCode::PilotDevice, "screenshot");
            let (width, height) = screen_size();
            if width <= 0 || height <= 0 {
                return Err(failed());
            }
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let copied = unsafe {
                let screen_dc = GetDC(None);
                let memory_dc = CreateCompatibleDC(Some(screen_dc));
                let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
                let previous = SelectObject(memory_dc, bitmap.into());
                let blit = BitBlt(
                    memory_dc,
                    0,
                    0,
                    width,
                    height,
                    Some(screen_dc),
                    0,
                    0,
                    SRCCOPY | CAPTUREBLT,
                );

                // BitBlt tidak ikut menggambar kursor; AI perlu melihatnya.
                let mut cursor = CURSORINFO {
                    cbSize: size_of::<CURSORINFO>() as u32,
                    ..Default::default()
                };
                if GetCursorInfo(&mut cursor).is_ok() && cursor.flags == CURSOR_SHOWING {
                    let _ = DrawIconEx(
                        memory_dc,
                        cursor.ptScreenPos.x,
                        cursor.ptScreenPos.y,
                        cursor.hCursor.into(),
                        0,
                        0,
                        0,
                        None,
                        DI_NORMAL,
                    );
                }

                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        // Tinggi negatif = baris dari atas ke bawah.
                        biHeight: -height,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                SelectObject(memory_dc, previous);
                let lines = GetDIBits(
                    memory_dc,
                    bitmap,
                    0,
                    height as u32,
                    Some(pixels.as_mut_ptr().cast::<c_void>()),
                    &mut info,
                    DIB_RGB_COLORS,
                );
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory_dc);
                ReleaseDC(None, screen_dc);
                blit.is_ok() && lines == height
            };
            if !copied {
                return Err(failed());
            }
            encode_bgra(&pixels, width as u32, height as u32)
        }
    }

    struct SendInputBackend;

    fn send(input: INPUT) -> Result<(), String> {
        let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        if sent == 1 {
            Ok(())
        } else {
            // Biasanya karena jendela tujuan berjalan sebagai Administrator.
            Err("Windows blocked the input (administrator window or secure desktop)".into())
        }
    }

    fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> Result<(), String> {
        send(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: data as u32,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
    }

    fn keyboard(key: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> Result<(), String> {
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(key),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
    }

    /// Tombol yang butuh tanda "extended" supaya tidak terbaca sebagai tombol numpad.
    fn is_extended(key: u16) -> bool {
        matches!(key, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C)
    }

    impl InputBackend for SendInputBackend {
        fn cursor(&mut self) -> Result<Point, String> {
            cursor().ok_or_else(|| "cannot read the cursor position".to_string())
        }

        fn move_to(&mut self, point: Point) -> Result<(), String> {
            let (width, height) = screen_size();
            let normalize = |value: i32, size: i32| {
                let last = (size - 1).max(1);
                (i64::from(value.clamp(0, last)) * 65_535 / i64::from(last)) as i32
            };
            mouse(
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                normalize(point.x, width),
                normalize(point.y, height),
                0,
            )
        }

        fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String> {
            let flags = match (button, down) {
                (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
                (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
                (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
                (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
            };
            mouse(flags, 0, 0, 0)
        }

        fn wheel(&mut self, dx: i32, dy: i32) -> Result<(), String> {
            if dy != 0 {
                // Di Windows nilai positif berarti menggulir ke atas.
                mouse(MOUSEEVENTF_WHEEL, 0, 0, -dy * WHEEL_DELTA)?;
            }
            if dx != 0 {
                mouse(MOUSEEVENTF_HWHEEL, 0, 0, dx * WHEEL_DELTA)?;
            }
            Ok(())
        }

        fn key(&mut self, key: Key, down: bool) -> Result<(), String> {
            let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if is_extended(key.0) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if !down {
                flags |= KEYEVENTF_KEYUP;
            }
            keyboard(key.0, scan, flags)
        }

        fn character(&mut self, character: char) -> Result<(), String> {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units).iter() {
                keyboard(0, *unit, KEYEVENTF_UNICODE)?;
            }
            for unit in character.encode_utf16(&mut units).iter() {
                keyboard(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)?;
            }
            Ok(())
        }
    }
}

pub use imp::{cursor, devices, key_down};
