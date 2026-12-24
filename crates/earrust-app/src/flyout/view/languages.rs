//! The list of languages on the settings page. Works like the lists of devices
//! on the cards.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, div, point, px,
};

use super::super::layout::{Layout, SettingsRow};
use super::super::picker::{Picker, Step, Verdict};
use super::super::pointer_guard::Pointer;
use super::devices::{on_screen, resize_duration};
use super::{FlyoutView, scroll_indicator, scrollbar, tab_stop};
use crate::components::{OnPointer, OptionRow, OptionTrigger, glyph};
use crate::preferences::ActiveLanguage;
use crate::settings::Language;
use crate::theme::Theme;

/// Presentation state of the list. Its entries go by their tags.
pub(super) struct Languages {
    pub(super) picker: Picker,
    pub(super) trigger: FocusHandle,
    scroll: ScrollHandle,
    /// Whether the page still has to scroll along with what unfolds.
    follows: bool,
}

impl Languages {
    pub(super) fn new(now: Instant, cx: &App) -> Self {
        Self {
            picker: Picker::new(now),
            trigger: tab_stop(cx),
            scroll: ScrollHandle::new(),
            follows: false,
        }
    }
}

/// How far to scroll the list so that an entry is in the middle, or as close to
/// it as possible.
fn centered(index: usize, height: Pixels, visible: Pixels, content: Pixels) -> Pixels {
    let middle = Layout::PICKER_MARGIN + height * (index as f32 + 0.5);
    let end = (content - visible).max(px(0.0));
    (middle - visible / 2.0).clamp(px(0.0), end)
}

impl FlyoutView {
    fn show_languages(&mut self, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        self.guard_clicks();
        let tags: Vec<_> = Language::all().map(Language::tag).collect();
        let current = self.preferences.read(cx).settings().language.tag();
        let layout = Layout::new(cx.global::<Theme>());
        let (duration, now) = (resize_duration(cx), Instant::now());
        let own = &mut self.languages;
        own.picker.open(&tags, Some(current), duration, now);
        let scrolled = centered(
            tags.iter().position(|tag| *tag == current).unwrap_or(0),
            layout.option_height(),
            layout.open_languages_height(tags.len(), self.max_height),
            layout.languages_height(tags.len()),
        );
        own.scroll.set_offset(point(px(0.0), -scrolled));
        own.follows = true;
        cx.notify();
    }

    fn on_languages_trigger(&mut self, event: &ClickEvent, cx: &mut Context<Self>) {
        let picker = &self.languages.picker;
        if event.is_keyboard() {
            let highlighted = picker.highlighted().filter(|_| picker.is_open());
            match highlighted.map(str::to_owned) {
                Some(tag) => self.choose_language(&tag, cx),
                None => self.show_languages(cx),
            }
        } else if event.click_count() > 1 {
            // The rest of a double-click must not undo the first half.
        } else if picker.is_open() {
            self.close_pickers(cx);
        } else {
            self.show_languages(cx);
        }
    }

    fn on_languages_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if !self.languages.picker.is_open() {
            if key == "down" {
                self.show_languages(cx);
                cx.stop_propagation();
            }
            return;
        }
        let Some(step) = Step::for_key(key) else {
            return;
        };
        cx.stop_propagation();
        if let Some(index) = self.languages.picker.step(step) {
            self.languages.scroll.scroll_to_item(index);
        }
        cx.notify();
    }

    fn choose_language(&mut self, tag: &str, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        if let Some(language) = Language::from_tag(tag) {
            self.preferences.update(cx, |preferences, cx| {
                preferences.set_language(language, cx);
            });
        }
    }

    fn on_language_click(&mut self, tag: &str, cx: &mut Context<Self>) {
        match self.languages.picker.click(tag) {
            Verdict::Choose => self.choose_language(tag, cx),
            Verdict::Close => self.close_pickers(cx),
            Verdict::Ignore => {}
        }
    }

    /// Height of the list once it is open; the rest of it scrolls.
    fn full_languages_height(&self, layout: Layout) -> Pixels {
        let count = self.languages.picker.order().len();
        layout.open_languages_height(count, self.max_height)
    }

    /// Height the open part of the list takes up right now.
    pub(super) fn languages_height(&self, now: Instant, layout: Layout) -> Pixels {
        self.full_languages_height(layout) * self.languages.picker.openness(now)
    }

    /// Scrolls the page along while the list unfolds, so that all of it is in
    /// view in the end. Returns whether anything is moving.
    pub(super) fn follow_languages(&mut self, now: Instant, cx: &App) -> bool {
        let is_moving = self.languages.picker.settle(now);
        if self.languages.follows && self.languages.picker.is_open() {
            self.reveal_setting(SettingsRow::Language, now, cx);
        }
        // Once more at the end, when the list has its full height.
        std::mem::replace(&mut self.languages.follows, is_moving) || is_moving
    }

    pub(super) fn languages_trigger(&self, cx: &Context<Self>) -> OptionTrigger {
        let language = self.preferences.read(cx).settings().language;
        let (click, key) = (cx.weak_entity(), cx.weak_entity());
        OptionTrigger {
            row: SettingsRow::Language,
            symbol: glyph::LANGUAGE,
            title: self.strings.language.into(),
            value: language.name(self.strings).into(),
            open: self.languages.picker.is_open(),
            focus: self.languages.trigger.clone(),
            scroll: self.settings_scroll.clone(),
            on_click: Rc::new(move |event, _, cx| {
                let _ = click.update(cx, |view, cx| view.on_languages_trigger(event, cx));
            }),
            on_key: Rc::new(move |event, _, cx| {
                let _ = key.update(cx, |view, cx| view.on_languages_key(event, cx));
            }),
        }
    }

    pub(super) fn languages_list(&self, now: Instant, cx: &Context<Self>) -> Option<AnyElement> {
        let own = &self.languages;
        let openness = own.picker.openness(now);
        if openness == 0.0 {
            return None;
        }
        let theme = cx.global::<Theme>();
        let layout = Layout::new(theme);
        let height = self.full_languages_height(layout);
        let current = self.preferences.read(cx).settings().language;
        let rows = (own.picker.order().iter())
            .filter_map(|tag| Language::from_tag(tag))
            .map(|language| self.language_row(language, language == current, cx));
        let handle = own.scroll.clone();
        let list = div()
            .size_full()
            // The page around it stays where it is while this is scrolled.
            .on_scroll(move |_, _, cx| {
                if handle.max_offset().y > px(0.0) {
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .id("languages")
                    .role(Role::ListBox)
                    .aria_label(self.strings.language)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&own.scroll)
                    .flex()
                    .flex_col()
                    .py(Layout::PICKER_MARGIN)
                    .children(rows),
            );
        let content = layout.languages_height(own.picker.order().len());
        let bar = scrollbar(&own.scroll, content).map(|bar| scroll_indicator(bar, theme));
        let unfolded = div()
            .flex_none()
            .w_full()
            .h(height * openness)
            .overflow_hidden()
            .opacity(openness)
            .child(div().relative().h(height).child(list).children(bar));
        Some(unfolded.into_any_element())
    }

    fn language_row(&self, language: Language, is_current: bool, cx: &Context<Self>) -> OptionRow {
        let tag = language.tag();
        // `act` returns whether it changes how the list looks.
        let pointer = |act: fn(&mut Picker, &str, Pointer) -> bool| {
            let view = cx.weak_entity();
            Rc::new(move |position, window: &mut _, cx: &mut App| {
                let Some(at) = on_screen(position, window) else {
                    return;
                };
                let _ = view.update(cx, |view, cx| {
                    let pointer = view.guard.judge(at, Instant::now());
                    if act(&mut view.languages.picker, tag, pointer) {
                        cx.notify();
                    }
                });
            }) as OnPointer
        };
        let view = cx.weak_entity();
        OptionRow {
            id: ElementId::from(SharedString::from(tag)),
            name: language.name(self.strings).into(),
            language_font: match language {
                Language::System => ActiveLanguage::get(cx).font,
                Language::Fixed(language) => language.font,
            },
            is_current,
            highlighted: self.languages.picker.highlighted() == Some(tag),
            on_hover: pointer(Picker::hover),
            on_press: pointer(|picker, tag, pointer| {
                picker.press(tag, pointer);
                false
            }),
            on_click: Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.on_language_click(tag, cx));
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_in_use_is_in_the_middle_if_it_can_be() {
        let height = px(30.0);
        let content = height * 15.0 + Layout::PICKER_MARGIN * 2.0;
        let visible = px(158.0);
        let scrolled = |index| centered(index, height, visible, content);
        assert_eq!(scrolled(0), px(0.0));
        assert_eq!(scrolled(7), content / 2.0 - visible / 2.0);
        assert_eq!(scrolled(14), content - visible);
        // Nothing to scroll.
        assert_eq!(centered(14, height, content, content), px(0.0));
    }
}
