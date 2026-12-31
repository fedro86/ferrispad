use std::cell::RefCell;
use std::rc::Rc;

use fltk::{app::Sender, frame::Frame, group::Flex, prelude::*, window::Window};

use crate::app::domain::messages::Message;
use crate::app::domain::settings::AppSettings;
use crate::app::services::updater::ReleaseInfo;
use crate::ui::dialogs::update::{show_update_available_dialog, show_update_installed};

pub struct BannerWidgets<'a> {
    pub banner_frame: &'a mut Frame,
    pub flex: &'a mut Flex,
    pub window: &'a mut Window,
}

#[derive(Default)]
pub struct UpdateController {
    pub pending_update: Option<ReleaseInfo>,
    /// An update is installed, but the user kept this version open (T0260).
    /// It still knows itself as the old one: without this it would offer the
    /// same update again.
    pub installed: bool,
}

impl UpdateController {
    pub fn show_banner(&self, version: &str, widgets: &mut BannerWidgets) {
        widgets.banner_frame.set_label(&format!(
            "  \u{1f980} FerrisPad {} is available - Click to view details or press ESC to dismiss",
            version
        ));
        widgets.banner_frame.show();
        widgets.flex.fixed(&*widgets.banner_frame, 30);
        widgets.window.redraw();
    }

    pub fn hide_banner(&self, widgets: &mut BannerWidgets) {
        widgets.banner_frame.hide();
        widgets.flex.fixed(&*widgets.banner_frame, 0);
        widgets.window.redraw();
    }

    pub fn receive_update(&mut self, release: ReleaseInfo, widgets: &mut BannerWidgets) {
        let version = release.version();
        self.pending_update = Some(release);
        self.show_banner(&version, widgets);
    }

    pub fn show_update_dialog(
        &mut self,
        settings: &Rc<RefCell<AppSettings>>,
        widgets: &mut BannerWidgets,
        theme_bg: (u8, u8, u8),
        sender: Sender<Message>,
    ) {
        if let Some(release) = self.pending_update.take() {
            if self.installed {
                show_update_installed(theme_bg);
            } else {
                show_update_available_dialog(widgets.window, release, settings, theme_bg, sender);
            }
            self.hide_banner(widgets);
        }
    }

    pub fn dismiss_banner(&self, widgets: &mut BannerWidgets) {
        self.hide_banner(widgets);
    }
}
