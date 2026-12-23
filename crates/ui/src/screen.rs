//! Where a window goes on the screen, and how large it may be.

/// Space that the bars of the system usually need at the top and at the bottom of the screen.
const BARS: (f64, f64) = if cfg!(target_os = "macos") {
    (38.0, 80.0)
} else if cfg!(windows) {
    (0.0, 48.0)
} else {
    (32.0, 48.0)
};

/// A place on the screen in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    /// What is left of a screen without the bars of the system.
    pub fn without_bars(self, scale: f64) -> Area {
        let (top, bottom) = (BARS.0 * scale, BARS.1 * scale);
        Area { y: self.y + top, height: (self.height - top - bottom).max(1.0), ..self }
    }
}

/// How a window fits into the free space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Upper left corner of the frame.
    pub corner: (f64, f64),
    /// Size of the contents without the frame.
    pub size: (f64, f64),
    /// Less than one if everything has to be drawn smaller.
    pub zoom: f64,
}

/// Puts a window into the middle. `size` is what its contents would like to have and `least` what they need.
/// If the space is not even enough for that, for example because the system enlarges everything, they are
/// drawn smaller, so that nobody misses the buttons at the bottom.
pub fn fit(free: Area, frame: (f64, f64), size: (f64, f64), least: (f64, f64)) -> Fit {
    let most = ((free.width - frame.0).max(1.0), (free.height - frame.1).max(1.0));
    let zoom = (most.0 / least.0).min(most.1 / least.1).min(1.0);
    let size = ((size.0 * zoom).min(most.0).floor(), (size.1 * zoom).min(most.1).floor());
    let corner = (
        free.x + ((free.width - frame.0 - size.0) / 2.0).floor(),
        free.y + ((free.height - frame.1 - size.1) / 2.0).floor(),
    );
    Fit { corner, size, zoom }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIZARD: (f64, f64) = (820.0, 560.0);

    fn scaled(size: (f64, f64), scale: f64) -> (f64, f64) {
        (size.0 * scale, size.1 * scale)
    }

    #[test]
    fn windows_stay_inside_of_the_free_space() {
        let studio = (1320.0, 840.0);
        // Width and height of the screen, and how much the system enlarges everything.
        for (width, height, scale) in [
            (1024.0, 768.0, 1.0),
            (1366.0, 768.0, 1.0),
            (1366.0, 768.0, 1.25),
            (1920.0, 1080.0, 1.0),
            (1920.0, 1080.0, 1.5),
            (1920.0, 1080.0, 2.0),
            (3840.0, 2160.0, 3.0),
            (800.0, 600.0, 1.0),
        ] {
            let free = Area { x: 100.0, y: 50.0, width, height }.without_bars(scale);
            let frame = scaled((16.0, 39.0), scale);
            for (size, least) in [(WIZARD, WIZARD), (studio, WIZARD)] {
                let fit = fit(free, frame, scaled(size, scale), scaled(least, scale));
                let case = format!("{width} x {height} at {scale}: {fit:?}");
                assert!(fit.corner.0 >= free.x && fit.corner.1 >= free.y, "{case}");
                assert!(fit.corner.0 + frame.0 + fit.size.0 <= free.x + free.width, "{case}");
                assert!(fit.corner.1 + frame.1 + fit.size.1 <= free.y + free.height, "{case}");
                // The contents still have the space they need, only everything is smaller.
                let factor = scale * fit.zoom;
                assert!(fit.size.0 / factor > least.0 - 2.0 && fit.size.1 / factor > least.1 - 2.0, "{case}");
                assert!(fit.zoom > 0.6, "still readable: {case}");
            }
        }
    }

    #[test]
    fn nothing_changes_where_there_is_enough_space() {
        let free = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1032.0 };
        let fit = fit(free, (16.0, 39.0), WIZARD, WIZARD);
        assert_eq!(fit, Fit { corner: (542.0, 216.0), size: WIZARD, zoom: 1.0 });
    }
}
