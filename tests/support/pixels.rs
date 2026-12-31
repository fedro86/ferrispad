//! What is on screen in a window, for the tests that look at pixels.

use fltk::draw;
use fltk::prelude::*;
use fltk::window::DoubleWindow;

/// The main window's pixels.
#[derive(PartialEq)]
pub struct Pixels {
    data: Vec<u8>,
    width: i32,
}

impl Pixels {
    pub fn of_window(window: &mut DoubleWindow) -> Self {
        window.redraw();
        for _ in 0..20 {
            let _ = fltk::app::wait_for(0.01);
        }
        window.make_current();
        let image = draw::capture_window(window).expect("the window's pixels");
        let w = image.data_w();
        let data = image
            .convert(fltk::enums::ColorDepth::Rgb8)
            .unwrap()
            .to_rgb_data();
        Self { data, width: w }
    }

    pub fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let i = 3 * (y * self.width + x) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}
