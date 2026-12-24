//! Draws a setup window and takes in what the user does with it. What there is
//! to say comes from [`Face`], what happens from [`Machine`].

use std::rc::Rc;
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui::{
    AnimationExt, AnyElement, App, Context, Div, ElementId, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Render, Role,
    ScrollHandle, SharedString, Size, Stateful, StatefulInteractiveElement, Styled, Task, Window,
    WindowControlArea, WindowTextSystem, div, prelude::FluentBuilder, px, size,
};

use super::face::{
    Body, Button, Face, Foot, Head, Line, Setting, SwitchFace, Versions, window_title,
};
use super::state::{Action, Command, HOLD, Machine, Screen};
use super::window::Signal;
use crate::components::{
    IconButton, LogoMark, LogoMotion, LogoPose, OnClick, Switch, TextButton, Tooltip, Typography,
    card, glyph, hint, icon, progress_bar, text_width, title, version_chip,
};
use crate::flyout::scroll_indicator;
use crate::motion::{self, Easing};
use crate::preferences::ActiveLanguage;
use crate::strings::Translation;
use crate::theme::Theme;

const TITLE_BAR: Pixels = px(40.0);
const LOGO: Pixels = px(88.0);
/// For a screen that is too low for everything, and for one that is even lower.
const SMALL_LOGO: Pixels = px(56.0);
const TINY_LOGO: Pixels = px(32.0);
/// Left and right of the content.
const MARGIN: Pixels = px(28.0);
/// How far a new part of a screen travels while it appears.
const TRAVEL: f32 = 8.0;

/// How long the old part takes to go. Most of it is gone after half of that,
/// which is when the new one appears: two texts in the same place are hard to
/// look at.
const LEAVE: Duration = motion::FLYOUT_CLOSE;

/// The parts of a [`Face`].
const HEAD: usize = 0;
const BODY: usize = 1;
const FOOT: usize = 2;

/// How large the window is, on a screen with this much room.
pub(super) fn window_size(theme: &Theme, room: Size<Pixels>) -> Size<Pixels> {
    let natural = natural_size(theme);
    size(
        natural.width.min(room.width),
        natural.height.min(room.height),
    )
}

/// The same for every screen. Grows with the text, but not everything in it is
/// text.
fn natural_size(theme: &Theme) -> Size<Pixels> {
    let scale = theme.metric.text_scale;
    size(
        px((440.0 * (1.0 + (scale - 1.0) * 0.6)).round()),
        px((230.0 + 190.0 * scale).round()),
    )
}

/// What was there before, on its way out.
struct Leaving {
    face: Face,
    since: Instant,
    /// Which parts are different now. The others have not moved.
    parts: [bool; 3],
    scroll: ScrollHandle,
}

pub(super) struct SetupView {
    machine: Machine,
    signals: Sender<Signal>,
    logo: LogoMotion,
    leaving: Option<Leaving>,
    /// Since when each part of the screen has been there.
    entered: [Instant; 3],
    root_focus: FocusHandle,
    primary_focus: FocusHandle,
    secondary_focus: FocusHandle,
    /// Of the progress, for the time in which there is no button.
    progress_focus: FocusHandle,
    /// Of everything between the logo and the buttons, which can be too much for
    /// a low screen.
    scroll: ScrollHandle,
    /// The size of the window in which that was laid out. `None` if something else
    /// is there now.
    laid_out: Option<Size<Pixels>>,
    /// Until something in the machine is due.
    wake: Option<Task<()>>,
}

impl SetupView {
    pub fn new(
        machine: Machine,
        signals: Sender<Signal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_global::<Theme>(|_, cx| cx.notify()).detach();
        let view = cx.weak_entity();
        // Windows asks when the user closes it in any other way than with our
        // own button. The answer is always no: whoever owns the window removes
        // it when nothing is going on any more.
        window.on_window_should_close(cx, move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                view.act(window, cx, |machine, _| machine.leave());
            });
            false
        });
        let tab_stop = |cx: &App| cx.focus_handle().tab_index(0).tab_stop(true);
        let now = Instant::now();
        let mut view = Self {
            machine,
            signals,
            logo: LogoMotion::at(LogoPose::Dots, now),
            leaving: None,
            entered: [now; 3],
            root_focus: cx.focus_handle(),
            primary_focus: tab_stop(cx),
            secondary_focus: tab_stop(cx),
            progress_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            laid_out: None,
            wake: None,
        };
        view.focus_main(window, cx);
        view.follow_up(window, cx);
        view
    }

    /// The window has just become visible: whatever creating it took is not
    /// part of the animation.
    pub fn enter(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.logo = LogoMotion::at(LogoPose::Dots, now);
        self.entered = [now; 3];
        cx.notify();
    }

    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    /// Only for the end, when nobody looks any more. Otherwise see [`Self::act`].
    pub fn machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }

    /// Passes something on to the machine and shows what comes of it.
    pub fn act(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Machine, Instant) -> Option<Command>,
    ) {
        let now = Instant::now();
        let reduce_motion = cx.global::<Theme>().reduce_motion;
        let turn = self.machine.turn();
        let before = self.face(now, cx);
        self.machine
            .hold_work(if reduce_motion { Duration::ZERO } else { HOLD });
        if let Some(command) = act(&mut self.machine, now) {
            // Only fails when the window is about to go.
            let _ = self.signals.try_send(Signal::Command(command));
        }
        let is_turned = self.machine.turn() != turn;
        self.turn_from(before, is_turned, now, cx);
        if is_turned {
            self.focus_main(window, cx);
        }
        self.follow_up(window, cx);
        cx.notify();
    }

    fn face(&self, now: Instant, cx: &App) -> Face {
        Face::of(&self.machine, ActiveLanguage::get(cx).strings, now)
    }

    /// Lets what is different now take the place of what was there `before`.
    /// On the same screen that is only the text: the rest moves by itself.
    fn turn_from(&mut self, before: Face, is_turned: bool, now: Instant, cx: &App) {
        let face = self.face(now, cx);
        let parts = [
            before.head != face.head,
            is_turned && before.body != face.body,
            is_turned && before.foot != face.foot,
        ];
        if !parts.contains(&true) {
            return;
        }
        for (entered, is_new) in self.entered.iter_mut().zip(parts) {
            if is_new {
                // Most of what was there is gone by then.
                *entered = now + LEAVE / 2;
            }
        }
        self.laid_out = None;
        let scroll = self.scroll.clone();
        if is_turned {
            self.scroll = ScrollHandle::new();
        }
        self.leaving = Some(Leaving {
            face: before,
            since: now,
            parts,
            scroll,
        });
    }

    /// Sees to what the machine wants later, and to a focus on a button that
    /// comes and goes.
    fn follow_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        if matches!(self.machine.screen(), Screen::Installing(_)) {
            let is_shown = self.machine.shows_cancel(now);
            if is_shown && self.progress_focus.is_focused(window) {
                self.secondary_focus.focus(window, cx);
            } else if !is_shown && self.secondary_focus.is_focused(window) {
                self.progress_focus.focus(window, cx);
            }
        }
        self.wake = self.machine.wake(now).map(|due| {
            cx.spawn_in(window, async move |view, cx| {
                let pause = due.saturating_duration_since(Instant::now());
                cx.background_executor().timer(pause).await;
                let _ = view.update_in(cx, |view, window, cx| {
                    view.act(window, cx, Machine::tick);
                });
            })
        });
    }

    /// Puts the focus on what Enter should do.
    fn focus_main(&self, window: &mut Window, cx: &mut App) {
        let focus = match self.machine.screen() {
            Screen::Loading => &self.root_focus,
            _ if self.machine.is_working() => &self.progress_focus,
            _ => &self.primary_focus,
        };
        focus.focus(window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            // Held down, it would first cancel and then close what comes of it.
            "escape" if event.is_held => {}
            "escape" => self.act(window, cx, Machine::escape),
            "tab" if event.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "down" => self.scroll(1.0),
            "up" => self.scroll(-1.0),
            // After a click next to the buttons.
            "enter" if self.root_focus.is_focused(window) && !event.is_held => {
                self.focus_main(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// By this many lines, or about that.
    fn scroll(&self, lines: f32) {
        let mut offset = self.scroll.offset();
        let end = self.scroll.max_offset().y;
        offset.y = (offset.y - px(24.0) * lines).clamp(-end, px(0.0));
        self.scroll.set_offset(offset);
    }

    fn pose(&self, now: Instant) -> LogoPose {
        match self.machine.screen() {
            Screen::Loading
            | Screen::Ready
            | Screen::Refused(_)
            | Screen::Installed { .. }
            | Screen::Confirm(_) => LogoPose::Logo,
            Screen::Installing(_) => LogoPose::Busy(self.machine.done(now)),
            Screen::Uninstalling(_) => LogoPose::Leaving(self.machine.done(now)),
            Screen::Removed(_) | Screen::NotInstalled => LogoPose::Dots,
            Screen::Rejected(_)
            | Screen::InstallFailed(_)
            | Screen::NotRemoved(_)
            | Screen::Incomplete(_)
            | Screen::Busy => LogoPose::Low,
        }
    }

    fn on_action(&self, action: Action, cx: &Context<Self>) -> OnClick {
        let view = cx.weak_entity();
        Rc::new(move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                view.act(window, cx, |machine, now| machine.press(action, now));
            });
        })
    }

    fn on_switch(&self, setting: Setting, cx: &Context<Self>) -> OnClick {
        let view = cx.weak_entity();
        Rc::new(move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                view.act(window, cx, |machine, _| {
                    match setting {
                        Setting::Autostart => machine.toggle_autostart(),
                        Setting::DeleteSettings => machine.toggle_delete_settings(),
                    }
                    None
                });
            });
        })
    }

    fn title_bar(&self, look: &Look, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let on_close: OnClick = Rc::new(move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                view.act(window, cx, |machine, _| machine.leave());
            });
        });
        let strings = look.language.strings;
        div()
            .flex_none()
            .h(TITLE_BAR)
            .flex()
            .items_center()
            .pr(px(5.0))
            .child(
                div()
                    .id("title-bar")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(px(16.0))
                    .flex()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .truncate()
                            .text_size(look.theme.metric.text_small)
                            .text_color(look.theme.color.text_muted)
                            .child(window_title(self.machine.mode(), strings)),
                    ),
            )
            .child(
                IconButton::new("close", glyph::CLOSE, strings.close, on_close)
                    .glyph_size(look.theme.metric.text_icon * 0.65),
            )
    }

    /// All of a face below the title bar. The one that is leaving takes no
    /// focus and is not read out.
    fn layer(
        &self,
        face: Face,
        look: &Look,
        shown: [Shown; 3],
        scroll: &ScrollHandle,
        cx: &Context<Self>,
    ) -> Div {
        let is_live = shown.iter().any(|part| part.is_live);
        let spoken = is_live.then(|| face.spoken(look.language.strings));
        let Face { head, body, foot } = face;
        let is_low = look.is_tight || matches!(body, Body::List(_));
        let label = head.title.clone();
        let logo_space = look.logo + look.logo_top + if look.is_tight { px(8.0) } else { px(16.0) };
        // As it was laid out in the last frame, and not before every part is in
        // its place.
        let visible = scroll.bounds().size.height;
        let content = visible + scroll.max_offset().y;
        let is_settled = shown.iter().all(|part| part.is_live && part.offset == 0.0);
        let bar = scroll_indicator(visible, content, -scroll.offset().y)
            .filter(|_| is_settled)
            .map(|(top, length)| {
                div()
                    .absolute()
                    .right(px(6.0))
                    .top(top)
                    .h(length)
                    .w(px(3.0))
                    .rounded_full()
                    .bg(look.theme.color.scrollbar)
            });
        // Whatever there is to say, the buttons below it stay in the window.
        let middle = div()
            .id(if is_live { "middle" } else { "leaving-middle" })
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .px(MARGIN)
            .flex()
            .flex_col()
            .items_center()
            .child(
                shown[HEAD].apply(div().flex_none().w_full().child(draw_head(
                    head,
                    look,
                    spoken.clone(),
                ))),
            )
            .child(
                shown[BODY].apply(
                    div()
                        .flex_grow(1.0)
                        .flex_shrink_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(self.body(body, label, look, is_live, cx)),
                ),
            );
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .child(div().flex_none().h(logo_space))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .child(middle)
                    .children(bar),
            )
            .child(
                shown[FOOT].apply(
                    div()
                        .flex_none()
                        .w_full()
                        .px(MARGIN)
                        .when(is_low, |foot| foot.pt(px(10.0)))
                        .child(self.foot(foot, is_low, spoken, look, cx)),
                ),
            )
    }

    fn body(
        &self,
        body: Body,
        label: SharedString,
        look: &Look,
        is_live: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let place = div()
            .flex_grow(1.0)
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center();
        match body {
            Body::Nothing => place.into_any_element(),
            Body::Switch(face) => {
                let on_toggle = self.on_switch(face.setting, cx);
                place
                    .child(switch_card(face, look, on_toggle))
                    .into_any_element()
            }
            Body::Progress(done) => place
                .justify_start()
                .pt(px(20.0))
                .child(
                    progress_bar(&look.theme, "progress", done, label)
                        .when(is_live, |bar| bar.track_focus(&self.progress_focus))
                        .w(px(240.0)),
                )
                .into_any_element(),
            Body::List(items) => list(items, look),
        }
    }

    /// `is_low` leaves out the row below the button if there is nothing in it.
    /// Elsewhere it keeps the button in its place; a list and a low window need
    /// the room.
    fn foot(
        &self,
        foot: Foot,
        is_low: bool,
        spoken: Option<SharedString>,
        look: &Look,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let metric = look.theme.metric;
        let is_live = spoken.is_some();
        let draw = |button: Button, id: &'static str, focus: &FocusHandle| {
            let mut element = TextButton::new(id, button.label, self.on_action(button.action, cx))
                .enabled(button.is_enabled);
            if is_live {
                element = element.focus(focus.clone());
            }
            if let Some(spoken) = &spoken {
                element = element.description(spoken.clone());
            }
            element
        };
        let primary = foot.primary.map(|button| {
            draw(button, "primary", &self.primary_focus)
                .primary(true)
                .large()
        });
        // Not carried over from the button of another screen.
        let fade = ElementId::from(("secondary-visible", u64::from(self.machine.turn())));
        let secondary = foot.secondary.map(|button| {
            let element = draw(button, "secondary", &self.secondary_focus);
            let is_visible = button.is_visible;
            div().with_spring(fade, motion::value(is_visible), move |place, phase| {
                place
                    .opacity(phase.0.clamp(0.0, 1.0))
                    .when(is_visible || phase.0 > 0.0, |place| place.child(element))
            })
        });
        let line = foot.line.map(|line| {
            look.line("small-print", line, metric.text_small)
                .text_color(look.theme.color.text_muted)
        });
        let has_second_row = !is_low || secondary.is_some() || line.is_some();
        div()
            .w_full()
            .pb(px(18.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .h(TextButton::large_height(&look.theme))
                    .flex()
                    .items_center()
                    .children(primary),
            )
            .when(has_second_row, |foot| {
                foot.child(
                    div()
                        .h(metric.text_small * 2.0)
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(secondary)
                        .children(line),
                )
            })
    }
}

/// What everything is drawn with in one frame.
struct Look {
    theme: Theme,
    language: &'static Translation,
    /// Not everything has the room that it should have.
    is_tight: bool,
    /// So much is missing that what is only nice to know is left out.
    is_tiny: bool,
    logo: Pixels,
    logo_top: Pixels,
    /// For the content, between the margins.
    width: Pixels,
    text_system: Rc<WindowTextSystem>,
}

impl Look {
    fn new(window: &Window, cx: &App) -> Self {
        let theme = *cx.global::<Theme>();
        let language = ActiveLanguage::get(cx);
        let viewport = window.viewport_size();
        let missing = natural_size(&theme).height - viewport.height;
        // Rounding alone must not change anything.
        let is_tight = missing > px(8.0);
        let is_tiny = missing > px(80.0);
        Self {
            theme,
            language,
            is_tight,
            is_tiny,
            logo: match (is_tight, is_tiny) {
                (_, true) => TINY_LOGO,
                (true, false) => SMALL_LOGO,
                (false, false) => LOGO,
            },
            logo_top: if is_tight { px(0.0) } else { px(10.0) },
            width: viewport.width - MARGIN * 2.0,
            text_system: window.text_system().clone(),
        }
    }

    /// How wide a text should be, so that its lines are about equally long
    /// instead of leaving a single word for the last one.
    fn balanced(&self, text: &SharedString, size: Pixels) -> Pixels {
        let whole = text_width(text, size, self.language.font, &self.text_system);
        let lines = (whole / self.width).ceil();
        if lines <= 1.0 {
            return self.width;
        }
        // Words do not end where it would be ideal.
        (whole / lines * 1.15).min(self.width)
    }

    /// A text in the middle, on as many lines as it needs. For the parent to set
    /// its size.
    fn centered(&self, text: SharedString, size: Pixels) -> Div {
        let place = div().max_w(self.balanced(&text, size));
        if !self.language.breaks_only_between_words() {
            return place.text_center().child(text);
        }
        // GPUI would begin a new line in the middle of a word.
        let words: Vec<_> = text
            .split_whitespace()
            .map(|word| div().flex_none().child(SharedString::from(word.to_owned())))
            .collect();
        place
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_x(size * 0.28)
            .children(words)
    }

    /// One line in the whole width. What is left out of a path is in its
    /// tooltip.
    fn line(&self, id: impl Into<ElementId>, line: Line, size: Pixels) -> Stateful<Div> {
        self.line_within(id, line, size, self.width)
    }

    fn line_within(
        &self,
        id: impl Into<ElementId>,
        line: Line,
        size: Pixels,
        width: Pixels,
    ) -> Stateful<Div> {
        let fits = |text: &SharedString| {
            text_width(text, size, self.language.font, &self.text_system) <= width
        };
        let text = line.shortened(fits);
        let full = line.full();
        div()
            .id(id)
            .max_w_full()
            .truncate()
            .text_size(size)
            .line_height(size * 1.4)
            .when(text != full, |element| element.tooltip(Tooltip::text(full)))
            .child(text)
    }
}

/// How far one part of a screen has come in or gone out.
#[derive(Clone, Copy)]
struct Shown {
    opacity: f32,
    offset: f32,
    is_live: bool,
}

impl Shown {
    const FULLY: Self = Self {
        opacity: 1.0,
        offset: 0.0,
        is_live: true,
    };

    fn apply(self, element: Div) -> Div {
        element
            .relative()
            .top(px(self.offset))
            .opacity(self.opacity)
    }
}

/// The title, what there is to say about it, and versions.
fn draw_head(head: Head, look: &Look, spoken: Option<SharedString>) -> impl IntoElement + use<> {
    let (color, metric) = (look.theme.color, look.theme.metric);
    let title = if head.is_name {
        let size = metric.text_body * if look.is_tiny { 1.5 } else { 2.0 };
        div()
            .child(head.title)
            .display_font(look.language.font)
            .text_size(size)
            .line_height(size * 1.25)
    } else {
        let size = metric.text_body * 1.5;
        look.centered(head.title, size)
            .display_font(look.language.font)
            .font_weight(FontWeight::NORMAL)
            .text_size(size)
            .line_height(size * 1.3)
    };
    // Below its name, that is what the program is for.
    let has_lines = !(head.is_name && look.is_tiny);
    let lines = head.lines.into_iter().filter(|_| has_lines);
    let lines = lines.enumerate().map(|(index, line)| {
        if line.path.is_some() {
            return look
                .line(("line", index), line, metric.text_small)
                .into_any_element();
        }
        look.centered(line.full(), metric.text_body)
            .line_height(metric.text_body * 1.45)
            .into_any_element()
    });
    let chip = |version: SharedString| version_chip(&look.theme, &version);
    let versions = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mt(px(6.0))
        .text_size(metric.text_small);
    let versions = match head.versions {
        Versions::None => None,
        Versions::One(version) => Some(versions.child(chip(version))),
        Versions::Change(from, to) => Some(
            versions
                .child(chip(from))
                .child(icon(glyph::FORWARD, metric.text_small, color.text_muted))
                .child(chip(to)),
        ),
    };
    div()
        .id("status")
        .when_some(spoken, |element, spoken| {
            element.role(Role::Status).aria_label(spoken)
        })
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .text_size(metric.text_body)
        .text_color(color.text_secondary)
        .child(title.text_color(color.text))
        .children(lines)
        .children(versions)
}

fn switch_card(face: SwitchFace, look: &Look, on_toggle: OnClick) -> impl IntoElement + use<> {
    let theme = &look.theme;
    let (id, symbol) = match face.setting {
        Setting::Autostart => ("autostart", glyph::STARTUP),
        Setting::DeleteSettings => ("delete-settings", glyph::SETTINGS),
    };
    let hint_text = face.hint.filter(|_| !look.is_tiny);
    card(theme).w_full().child(
        div()
            .pl(px(14.0))
            .pr(px(10.0))
            .py(px(11.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(icon(
                symbol,
                theme.metric.text_icon,
                theme.color.text_secondary,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(title(theme, face.title.into()))
                    .children(hint_text.map(|text| hint(theme, text))),
            )
            .child(Switch::new(id, face.on, face.title, on_toggle)),
    )
}

/// What is left after an uninstallation. Usually all of it fits; below a long
/// title or on a low screen it scrolls together with that.
fn list(items: Vec<Line>, look: &Look) -> AnyElement {
    let (color, metric) = (look.theme.color, look.theme.metric);
    let padding = px(14.0);
    let bullet = px(16.0);
    let width = look.width - padding * 2.0 - bullet - px(2.0);
    let rows = items.into_iter().enumerate().map(|(index, line)| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .w(bullet)
                    .child(div().size(px(4.0)).rounded_full().bg(color.text_muted)),
            )
            .child(look.line_within(("left", index), line, metric.text_small, width))
    });
    div()
        .w_full()
        .pt(px(6.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(hint(&look.theme, look.language.strings.uninstall_left).flex_none())
        .child(
            card(&look.theme)
                .w_full()
                .px(padding)
                .py(px(6.0))
                .gap(px(3.0))
                .text_color(color.text_secondary)
                .children(rows),
        )
        .into_any_element()
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let look = Look::new(window, cx);
        let theme = look.theme;
        // Whether there is more than can be seen is only known after it was laid
        // out once. One more frame shows that, whatever comes of it.
        let layout = Some(window.viewport_size());
        let mut is_moving = self.laid_out != layout;
        self.laid_out = layout;

        let heights = if theme.reduce_motion {
            LogoMark::STILL
        } else {
            self.logo.set(self.pose(now), now);
            let (heights, moves) = self.logo.advance(now);
            is_moving |= moves;
            heights
        };

        let mut entering = [Shown::FULLY; 3];
        let mut leaving = None;
        if theme.reduce_motion {
            self.leaving = None;
        } else {
            entering = self.entered.map(|since| {
                let phase = motion::progress(since, now, motion::REVEAL, Easing::Out);
                is_moving |= phase < 1.0;
                Shown {
                    opacity: phase,
                    offset: TRAVEL * (1.0 - phase),
                    is_live: true,
                }
            });
            if let Some(old) = &self.leaving {
                let phase = motion::progress(old.since, now, LEAVE, Easing::Out);
                if phase < 1.0 {
                    is_moving = true;
                    let shown = old.parts.map(|is_leaving| Shown {
                        // The others are there already, in the new layer.
                        opacity: if is_leaving { 1.0 - phase } else { 0.0 },
                        offset: -TRAVEL / 2.0 * phase,
                        is_live: false,
                    });
                    let face = old.face.clone();
                    leaving = Some(
                        self.layer(face, &look, shown, &old.scroll, cx)
                            .id("leaving"),
                    );
                } else {
                    self.leaving = None;
                }
            }
        }
        if is_moving {
            window.request_animation_frame();
        }

        let logo = div()
            .absolute()
            .top(look.logo_top)
            .w_full()
            .flex()
            .justify_center()
            .child(LogoMark::new(heights, look.logo));
        let live = self
            .layer(self.face(now, cx), &look, entering, &self.scroll, cx)
            .id("live");
        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(Self::on_key))
            .text_font(look.language.font)
            .text_size(theme.metric.text_body)
            .text_color(theme.color.text)
            .bg(theme.color.surface)
            .child(self.title_bar(&look, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(logo)
                    .children(leaving)
                    .child(live),
            )
    }
}
