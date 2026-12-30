//! Fixed sizes of the flyout's parts. The window has to be sized before its
//! content is drawn, so every height is known up front instead of measured.

use std::ops::Range;

use gpui::{Pixels, px};

use super::rows::Item;
use crate::theme::Theme;

/// The rows of the settings page that hold controls, from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsRow {
    Animations,
    Spectrum,
    VolumeSound,
    Boost,
    Autostart,
    Shortcut,
    Language,
    Update,
    CheckUpdates,
    SoundSettings,
    Star,
}

impl SettingsRow {
    pub const ALL: [Self; 11] = [
        Self::Animations,
        Self::Spectrum,
        Self::VolumeSound,
        Self::Boost,
        Self::Autostart,
        Self::Shortcut,
        Self::Language,
        Self::Update,
        Self::CheckUpdates,
        Self::SoundSettings,
        Self::Star,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    text_scale: f32,
}

impl Layout {
    /// Space around the cards.
    pub const PADDING: f32 = 12.0;
    /// Space between the app list and the footer.
    pub const LIST_END: Pixels = px(8.0);
    pub const CARD_BORDER: Pixels = px(1.0);
    pub const CARD_GAP: Pixels = px(8.0);
    pub const CARD_PADDING: Pixels = px(6.0);
    /// Above and below the rows of an open list of devices.
    pub const PICKER_MARGIN: Pixels = px(4.0);
    /// Rows with a slider and a mute button.
    pub const MASTER_CONTROLS: Pixels = px(36.0);
    pub const ROW_CONTROLS: Pixels = px(32.0);
    /// Settings in the first card, the language included.
    const OPTIONS: usize = 7;
    /// Tallest the flyout gets, however large the screen: all settings and the
    /// least of the list of languages fit at the usual text size.
    const MAX_HEIGHT: f32 = 868.0;

    pub fn new(theme: &Theme) -> Self {
        Self {
            text_scale: theme.metric.text_scale,
        }
    }

    fn text(self, height: f32) -> Pixels {
        px((height * self.text_scale).round())
    }

    /// Grows with the text, but slower, so it still fits next to the tray.
    pub fn width(self) -> f32 {
        (372.0 * (1.0 + (self.text_scale - 1.0) * 0.55)).round()
    }

    pub fn max_height(self, available: f32) -> f32 {
        Self::MAX_HEIGHT
            .max(Self::MAX_HEIGHT * self.text_scale * 0.8)
            .min(available)
    }

    pub fn device_name_height(self) -> Pixels {
        self.text(19.0)
    }

    pub fn subtitle_height(self) -> Pixels {
        self.text(16.0)
    }

    pub fn numeral_height(self) -> Pixels {
        self.text(58.0)
    }

    /// A device, on its card as well as in the list.
    pub fn device_row_height(self) -> Pixels {
        self.device_name_height() + self.subtitle_height() + px(11.0)
    }

    pub fn calls_height(self) -> Pixels {
        self.text(24.0) + px(6.0)
    }

    /// The options that unfold under a device in the list.
    pub fn picker_details_height(self) -> Pixels {
        Self::ROW_CONTROLS + self.calls_height() + px(6.0)
    }

    /// The open list of devices as far as it needs space, including its
    /// margins. `details` is how many rows show their options.
    pub fn picker_height(self, devices: usize, details: f32) -> Pixels {
        self.device_row_height() * devices as f32
            + self.picker_details_height() * details
            + Self::PICKER_MARGIN * 2.0
    }

    /// An entry of a list that has nothing but a name.
    pub fn option_height(self) -> Pixels {
        self.device_name_height() + px(15.0)
    }

    /// The least of a list that has to fit: enough to see that it scrolls.
    pub fn min_picker_height(self) -> Pixels {
        self.device_row_height() * 2.5
    }

    fn output_card_height(self) -> Pixels {
        self.device_row_height()
            + self.numeral_height()
            + Self::MASTER_CONTROLS
            + (Self::CARD_PADDING + Self::CARD_BORDER) * 2.0
    }

    pub fn input_card_height(self, has_input: bool) -> Pixels {
        let controls = if has_input {
            Self::ROW_CONTROLS
        } else {
            px(0.0)
        };
        self.device_row_height() + controls + (Self::CARD_PADDING + Self::CARD_BORDER) * 2.0
    }

    pub fn section_height(self) -> Pixels {
        self.text(18.0) + px(18.0)
    }

    pub fn row_title_height(self) -> Pixels {
        self.text(18.0)
    }

    pub fn app_row_height(self) -> Pixels {
        self.row_title_height() + px(20.0 + 8.0)
    }

    pub fn item_height(self, item: &Item) -> Pixels {
        match item {
            Item::Group(_) => self.group_height(),
            Item::App { .. } => self.app_row_height(),
        }
    }

    /// The open list of outputs under an app. It scrolls on its own if it does
    /// not fit below that app in the longest list of apps there can be.
    pub fn routes_height(self, routes: usize, has_input: bool, available: f32) -> Pixels {
        let taken = self.chrome_height(has_input) + self.app_row_height();
        let room = px(self.max_height(available)) - taken;
        self.picker_height(routes, 0.0)
            .min(room.max(self.min_picker_height()))
    }

    /// A line of text that unfolds under an app.
    pub fn note_height(self) -> Pixels {
        self.subtitle_height() + px(10.0)
    }

    /// Heading of the apps on another output: a row like theirs, set apart.
    pub fn group_height(self) -> Pixels {
        self.app_row_height() + px(9.0)
    }

    pub fn empty_height(self) -> Pixels {
        self.text(36.0) + px(92.0)
    }

    pub fn footer_height(self) -> Pixels {
        self.text(18.0) + px(24.0)
    }

    /// Everything around the app list while no list of devices is open.
    pub fn chrome_height(self, has_input: bool) -> Pixels {
        px(Self::PADDING)
            + self.output_card_height()
            + Self::CARD_GAP
            + self.input_card_height(has_input)
            + self.section_height()
            + Self::LIST_END
            + self.footer_height()
    }

    pub fn page_header_height(self) -> Pixels {
        self.text(20.0) + px(28.0)
    }

    fn setting_height(self) -> Pixels {
        self.text(36.0) + px(22.0)
    }

    fn link_height(self) -> Pixels {
        self.text(18.0) + px(28.0)
    }

    pub fn settings_row_height(self, row: SettingsRow) -> Pixels {
        match row {
            SettingsRow::SoundSettings => self.link_height(),
            _ => self.setting_height(),
        }
    }

    pub fn about_height(self) -> Pixels {
        self.text(18.0) + px(26.0)
    }

    /// A card of settings with dividers between its rows.
    fn settings_card_height(self, rows: usize) -> Pixels {
        self.setting_height() * rows as f32 + Self::CARD_BORDER * (rows + 1) as f32
    }

    /// The links: one that is nothing but a name, and one with a line below it.
    fn links_card_height(self) -> Pixels {
        self.link_height() + self.setting_height() + Self::CARD_BORDER * 3.0
    }

    /// The list of languages with its margins if nothing had to scroll.
    pub fn languages_height(self, languages: usize) -> Pixels {
        self.option_height() * languages as f32 + Self::PICKER_MARGIN * 2.0
    }

    /// Enough to see that it scrolls, and little enough that at the usual text
    /// size the page does not have to scroll as well.
    fn min_languages_height(self) -> Pixels {
        self.option_height() * 3.5
    }

    /// The open list of languages. It takes the room that the settings leave
    /// and scrolls on its own. Where they leave none, the page scrolls too.
    pub fn open_languages_height(self, languages: usize, available: f32) -> Pixels {
        let room = px(self.max_height(available)) - self.settings_height(px(0.0));
        self.languages_height(languages)
            .min(room.max(self.min_languages_height()))
    }

    /// Everything below the header of the settings page: the options in one
    /// card, the updates in another and two links in the last one. `languages`
    /// is how high the list of them is right now.
    pub fn settings_content_height(self, languages: Pixels) -> Pixels {
        self.settings_card_height(Self::OPTIONS)
            + languages
            + Self::CARD_GAP
            + self.settings_card_height(2)
            + Self::CARD_GAP
            + self.links_card_height()
            + self.about_height()
    }

    /// The settings page if nothing had to scroll.
    fn settings_height(self, languages: Pixels) -> Pixels {
        self.page_header_height() + self.settings_content_height(languages)
    }

    /// The settings page on a screen with `available` room; what does not fit
    /// scrolls below the header.
    pub fn settings_page_height(self, languages: Pixels, available: f32) -> Pixels {
        self.settings_height(languages)
            .min(px(self.max_height(available)))
    }

    /// Where a row is within the content of the settings page. The one of the
    /// language includes the list that unfolds below it.
    pub fn settings_row(self, row: SettingsRow, languages: Pixels) -> Range<Pixels> {
        let options = px(0.0);
        let updates =
            options + self.settings_card_height(Self::OPTIONS) + languages + Self::CARD_GAP;
        let links = updates + self.settings_card_height(2) + Self::CARD_GAP;
        let setting = self.setting_height() + Self::CARD_BORDER;
        let link = self.link_height() + Self::CARD_BORDER;
        // The card, and what is above the row in it.
        let (card, above) = match row {
            SettingsRow::Animations => (options, px(0.0)),
            SettingsRow::Spectrum => (options, setting),
            SettingsRow::VolumeSound => (options, setting * 2.0),
            SettingsRow::Boost => (options, setting * 3.0),
            SettingsRow::Autostart => (options, setting * 4.0),
            SettingsRow::Shortcut => (options, setting * 5.0),
            SettingsRow::Language => (options, setting * 6.0),
            SettingsRow::Update => (updates, px(0.0)),
            SettingsRow::CheckUpdates => (updates, setting),
            SettingsRow::SoundSettings => (links, px(0.0)),
            SettingsRow::Star => (links, link),
        };
        let height = self.settings_row_height(row);
        let top = card + Self::CARD_BORDER + above;
        let unfolded = if row == SettingsRow::Language {
            languages
        } else {
            px(0.0)
        };
        top..top + height + unfolded
    }

    /// The whole flyout while there is no output; there may be an input.
    pub fn message_height(self, has_input: bool) -> Pixels {
        let input = if has_input {
            self.input_card_height(true) + px(Self::PADDING)
        } else {
            px(0.0)
        };
        self.empty_height() + px(48.0) + input + self.footer_height()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(text_scale: f32) -> Layout {
        Layout { text_scale }
    }

    #[test]
    fn rows_of_the_settings_follow_each_other() {
        for scale in [1.0, 1.6, 2.25] {
            let layout = layout(scale);
            for list in [px(0.0), px(77.0), layout.languages_height(15)] {
                let rows = SettingsRow::ALL.map(|row| layout.settings_row(row, list));
                for pair in rows.windows(2) {
                    assert!(pair[0].end < pair[1].start, "{scale}: {pair:?}");
                }
                assert_eq!(rows[0].start, Layout::CARD_BORDER);
                // Below the last row there is its card's border and the version.
                assert_eq!(
                    rows[SettingsRow::ALL.len() - 1].end
                        + Layout::CARD_BORDER
                        + layout.about_height(),
                    layout.settings_content_height(list)
                );
            }
        }
    }

    #[test]
    fn a_long_list_of_languages_does_not_push_the_settings_away() {
        for scale in [1.0, 1.6, 2.25] {
            let layout = layout(scale);
            let available = 1300.0;
            let few = layout.open_languages_height(3, available);
            assert_eq!(few, layout.languages_height(3), "as high as needed");
            let many = layout.open_languages_height(60, available);
            let most = px(layout.max_height(available));
            let height = layout.settings_height(many);
            if many > layout.min_languages_height() {
                assert_eq!(height, most, "{scale}");
            } else {
                assert!(scale > 1.0 && height >= most, "{scale}");
            }
            // On a small screen the page scrolls, but never without the row in
            // sight that the list belongs to.
            for available in [500.0, 700.0] {
                let list = layout.open_languages_height(60, available);
                let row = layout.settings_row(SettingsRow::Language, list);
                let room = px(available) - layout.page_header_height();
                assert!(row.end - row.start <= room, "{scale} on {available}");
                assert!(list >= layout.min_languages_height());
            }
        }
    }

    /// Together with its app the list can always be in view as a whole.
    #[test]
    fn a_list_of_outputs_fits_below_its_app() {
        for scale in [1.0, 1.6, 2.25] {
            let layout = layout(scale);
            let available = 1300.0;
            let few = layout.routes_height(2, true, available);
            assert_eq!(few, layout.picker_height(2, 0.0), "as high as needed");
            let many = layout.routes_height(40, true, available);
            let flyout = layout.chrome_height(true) + layout.app_row_height() + many;
            assert_eq!(flyout, px(layout.max_height(available)), "{scale}");
            // On a tiny screen there is at least something to see.
            let least = layout.routes_height(40, true, 100.0);
            assert_eq!(least, layout.min_picker_height());
        }
    }

    #[test]
    fn the_settings_are_only_as_high_as_the_screen_allows() {
        for scale in [1.0, 1.6, 2.25] {
            let layout = layout(scale);
            let full = layout.settings_height(px(0.0));
            assert_eq!(layout.settings_page_height(px(0.0), 4000.0), full);
            assert_eq!(layout.settings_page_height(px(0.0), 300.0), px(300.0));
        }
        // An ordinary screen shows all of them.
        assert_eq!(
            layout(1.0).settings_page_height(px(0.0), 748.0),
            layout(1.0).settings_height(px(0.0))
        );
    }
}
