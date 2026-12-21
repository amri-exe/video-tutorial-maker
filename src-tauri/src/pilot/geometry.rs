//! Hitungan murni: skala koordinat screenshot ke layar, dan lintasan mouse.

use crate::settings::MouseSpeed;

use super::action::Point;

/// Sisi terpanjang screenshot yang dikirim ke AI.
pub const IMAGE_MAX_LONG_EDGE: u32 = 1280;

/// Hubungan antara layar asli dan screenshot yang diperkecil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub screen_width: u32,
    pub screen_height: u32,
    pub image_width: u32,
    pub image_height: u32,
}

impl Scale {
    /// Memperkecil layar supaya sisi terpanjang tidak melebihi `max_long_edge`.
    /// Layar yang sudah kecil tidak diperbesar.
    pub fn fit(screen_width: u32, screen_height: u32, max_long_edge: u32) -> Self {
        let long = screen_width.max(screen_height).max(1);
        let factor = (f64::from(max_long_edge) / f64::from(long)).min(1.0);
        let shrink = |side: u32| ((f64::from(side) * factor).round() as u32).max(1);
        Self {
            screen_width,
            screen_height,
            image_width: shrink(screen_width),
            image_height: shrink(screen_height),
        }
    }

    /// Titik dari AI (ukuran screenshot) ke titik layar asli, dijepit ke dalam layar.
    pub fn to_screen(&self, point: Point) -> Point {
        let map = |value: i32, image: u32, screen: u32| {
            let scaled = (f64::from(value) + 0.5) * f64::from(screen) / f64::from(image.max(1));
            (scaled.floor() as i64).clamp(0, i64::from(screen.max(1)) - 1) as i32
        };
        Point::new(
            map(point.x, self.image_width, self.screen_width),
            map(point.y, self.image_height, self.screen_height),
        )
    }

    /// Titik layar asli ke ukuran screenshot (untuk melaporkan posisi kursor ke AI).
    pub fn to_image(&self, point: Point) -> Point {
        let map = |value: i32, image: u32, screen: u32| {
            let scaled = f64::from(value) * f64::from(image) / f64::from(screen.max(1));
            (scaled.floor() as i64).clamp(0, i64::from(image.max(1)) - 1) as i32
        };
        Point::new(
            map(point.x, self.image_width, self.screen_width),
            map(point.y, self.image_height, self.screen_height),
        )
    }
}

/// Jarak waktu antar titik lintasan.
pub const PATH_TICK_MS: u64 = 8;

fn duration_ms(distance: f64, speed: MouseSpeed) -> f64 {
    let (base, per_px, max) = match speed {
        MouseSpeed::Slow => (260.0, 1.1, 1400.0),
        MouseSpeed::Medium => (160.0, 0.6, 900.0),
        MouseSpeed::Fast => (80.0, 0.3, 450.0),
    };
    (base + distance * per_px).min(max)
}

/// Lintasan melengkung dari `from` ke `to` (kurva Bézier kuadrat), pelan di
/// awal dan akhir. Titik terakhir selalu tepat `to`.
pub fn mouse_path(from: Point, to: Point, speed: MouseSpeed) -> Vec<Point> {
    let dx = f64::from(to.x - from.x);
    let dy = f64::from(to.y - from.y);
    let distance = (dx * dx + dy * dy).sqrt();
    if distance < 2.0 {
        return vec![to];
    }
    let steps = ((duration_ms(distance, speed) / PATH_TICK_MS as f64).round() as usize).max(2);

    // Titik kendali digeser tegak lurus dari garis lurus, supaya melengkung.
    let bend = (distance * 0.12).min(120.0);
    // Arah lengkung ditentukan dari posisi, jadi hasilnya tetap sama tiap kali diuji.
    let side = if (from.x + from.y + to.x + to.y) % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    let control_x = f64::from(from.x) + dx / 2.0 - dy / distance * bend * side;
    let control_y = f64::from(from.y) + dy / 2.0 + dx / distance * bend * side;

    let mut points = Vec::with_capacity(steps);
    for index in 1..=steps {
        let linear = index as f64 / steps as f64;
        let t = linear * linear * (3.0 - 2.0 * linear);
        let inverse = 1.0 - t;
        let x = inverse * inverse * f64::from(from.x)
            + 2.0 * inverse * t * control_x
            + t * t * f64::from(to.x);
        let y = inverse * inverse * f64::from(from.y)
            + 2.0 * inverse * t * control_y
            + t * t * f64::from(to.y);
        points.push(Point::new(x.round() as i32, y.round() as i32));
    }
    if let Some(last) = points.last_mut() {
        *last = to;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_shrinks_large_screens_only() {
        let scale = Scale::fit(1920, 1080, 1280);
        assert_eq!((scale.image_width, scale.image_height), (1280, 720));
        let scale = Scale::fit(2560, 1440, 1280);
        assert_eq!((scale.image_width, scale.image_height), (1280, 720));
        let scale = Scale::fit(1024, 768, 1280);
        assert_eq!((scale.image_width, scale.image_height), (1024, 768));
        let scale = Scale::fit(1080, 1920, 1280);
        assert_eq!((scale.image_width, scale.image_height), (720, 1280));
    }

    #[test]
    fn to_screen_maps_to_pixel_centres_and_clamps() {
        let scale = Scale::fit(2560, 1440, 1280);
        assert_eq!(scale.to_screen(Point::new(0, 0)), Point::new(1, 1));
        assert_eq!(scale.to_screen(Point::new(640, 360)), Point::new(1281, 721));
        assert_eq!(
            scale.to_screen(Point::new(1279, 719)),
            Point::new(2559, 1439)
        );
        assert_eq!(scale.to_screen(Point::new(5000, -20)), Point::new(2559, 0));

        let same = Scale::fit(1280, 720, 1280);
        assert_eq!(same.to_screen(Point::new(300, 200)), Point::new(300, 200));
    }

    #[test]
    fn to_image_is_the_inverse_direction() {
        let scale = Scale::fit(2560, 1440, 1280);
        assert_eq!(scale.to_image(Point::new(1281, 721)), Point::new(640, 360));
        assert_eq!(
            scale.to_image(Point::new(9999, 9999)),
            Point::new(1279, 719)
        );
    }

    #[test]
    fn path_ends_exactly_on_target_and_stays_near_the_line() {
        let from = Point::new(100, 100);
        let to = Point::new(900, 500);
        for speed in [MouseSpeed::Slow, MouseSpeed::Medium, MouseSpeed::Fast] {
            let path = mouse_path(from, to, speed);
            assert_eq!(*path.last().unwrap(), to);
            assert!(path.len() >= 2);
            for point in &path {
                assert!((0..=1000).contains(&point.x) && (0..=700).contains(&point.y));
            }
        }
        let slow = mouse_path(from, to, MouseSpeed::Slow).len();
        let fast = mouse_path(from, to, MouseSpeed::Fast).len();
        assert!(slow > fast);
    }

    #[test]
    fn path_bends_away_from_the_straight_line() {
        let path = mouse_path(Point::new(0, 0), Point::new(800, 0), MouseSpeed::Medium);
        assert!(path.iter().any(|point| point.y.abs() > 20));
    }

    #[test]
    fn tiny_moves_jump_straight_to_the_target() {
        assert_eq!(
            mouse_path(Point::new(10, 10), Point::new(11, 10), MouseSpeed::Slow),
            vec![Point::new(11, 10)]
        );
    }
}
