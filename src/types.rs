pub const DEFAULT_WIDTH: u16 = 80;
pub const DEFAULT_HEIGHT: u16 = 24;
pub const STATUS_BAR_HEIGHT: u16 = 2;

#[derive(Copy, Clone, Debug)]
pub struct TTYDimensions {
    pub width: u16,
    pub height: u16,
}

impl TTYDimensions {
    pub fn current() -> TTYDimensions {
        // A newly created PTY may report a size of 0x0 until its first resize.
        match termion::terminal_size() {
            Ok((width, height)) if width > 0 && height > 0 => TTYDimensions {
                width,
                height: height.max(STATUS_BAR_HEIGHT + 1),
            },
            _ => TTYDimensions::default(),
        }
    }

    pub fn without_status_bar(&self) -> TTYDimensions {
        TTYDimensions {
            width: self.width,
            height: self.height.saturating_sub(STATUS_BAR_HEIGHT),
        }
    }
}

impl Default for TTYDimensions {
    fn default() -> TTYDimensions {
        TTYDimensions {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
        }
    }
}
