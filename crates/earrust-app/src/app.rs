//! Glue: connects the tray icon, the mixer, the theme and the flyout.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use earrust_core::Flow;
use earrust_theme::{SystemTheme, ThemeWatcher};
use gpui::{App, AppContext, Context, Entity, FutureExt, Global};

use crate::autostart::{Autostart, PretendAutostart};
use crate::cli::Options;
use crate::components::AppRow;
use crate::engine::{
    Adjustment, Bridge, Change, Mixer, Source, Target, VolumeSound, VolumeSoundHandle,
};
use crate::flyout::{Flyout, FlyoutOptions};
use crate::icons::Icons;
use crate::platform::instance::Identity;
use crate::platform::menu::{self, MenuChoice};
use crate::platform::run_key::RunKey;
use crate::platform::{self, locale, taskbar};
use crate::preferences::{ActiveLanguage, Preferences, PreferencesHandle};
use crate::settings::{Settings, SettingsFile};
use crate::strings::Translation;
use crate::theme::{Mode, ThemeSource};
use crate::tray::{HotkeyStatus, Speaker, Tray, TrayEvent, TrayFace};
use crate::updates::{self, Ending, LastCheck, Relaunched, Updates, UpdatesHandle};
use crate::wheel::WheelSteps;

/// Pace of the `--cycle-theme` development flag.
const CYCLE_INTERVAL: Duration = Duration::from_secs(2);

/// How long quitting waits for a restart that has to be undone first. That is
/// done in a moment, unless the disk hangs: without a limit, the process would
/// then stay for good, and nobody could see it.
const QUIT_PATIENCE: Duration = Duration::from_secs(120);

/// Whether the configured global shortcut is registered with Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HotkeyState(pub HotkeyStatus);

impl Global for HotkeyState {}

struct Shell {
    /// Language forced by the command line.
    fixed_language: Option<&'static Translation>,
    _watcher: Option<ThemeWatcher>,
    theme: ThemeSource,
    mixer: Entity<Mixer>,
    flyout: Entity<Flyout>,
    tray: Rc<Tray>,
    preferences: Entity<Preferences>,
    recording_shortcut: bool,
    updates: Entity<Updates>,
    ending: Rc<Ending>,
    /// This process is about to end. Nothing may bring it back.
    quitting: bool,
    wheel: WheelSteps,
}

/// Keeps the shell alive as long as the app runs.
struct ShellHandle(Entity<Shell>);

impl Global for ShellHandle {}

/// Sets everything up; afterwards the app is a tray icon waiting for events.
/// `exe` is this program, the file that an update replaces, and `ending`
/// learns when the user quits.
pub fn start(
    options: Options,
    identity: Identity,
    exe: Option<PathBuf>,
    ending: Rc<Ending>,
    cx: &mut App,
) -> Result<()> {
    let file = match &options.config {
        Some(path) => Some(SettingsFile::at(path.clone())),
        // Trying something out must not change what the user has set.
        None if options.is_development() => None,
        None => SettingsFile::in_app_data(),
    };
    let last_check = file.as_ref().map(|file| LastCheck::next_to(file.path()));
    let preferences = cx.new(|cx| Preferences::load(file, autostart(options.source), cx));
    let settings = preferences.read(cx).settings();
    cx.set_global(PreferencesHandle(preferences.clone()));
    let new_versions = cx.new(|cx| {
        Updates::new(
            updates::Source::of(&options),
            exe,
            options.relaunch_args.clone(),
            last_check,
            preferences.clone(),
            cx,
        )
    });
    cx.set_global(UpdatesHandle(new_versions.clone()));

    let language = language(options.language, settings);
    cx.set_global(ActiveLanguage(language));
    let system = SystemTheme::read();
    let theme = ThemeSource::new((&system).into(), settings.animations, options.theme);
    Icons::install(cx)?;
    install_theme(&theme, cx);

    let (bridge, updates) = Bridge::start(options.source)?;
    bridge.stop_on_panic();
    let mixer = cx.new(|cx| {
        let mut mixer = Mixer::new(bridge);
        mixer.set_boost(settings.boost, cx);
        mixer
    });
    // Every way out of the event loop comes past here: quitting, a new version
    // taking over, and Windows ending the session. `main` ends the process
    // right afterwards, and no thread gets to finish anything then.
    cx.on_app_quit({
        let mixer = mixer.clone();
        move |cx| {
            mixer.read(cx).shut_down();
            async {}
        }
    })
    .detach();
    let sound = cx.new(|_| VolumeSound::new(options.source, preferences.clone()));
    cx.set_global(VolumeSoundHandle(sound));
    let (tray, events) = Tray::new(face(&mixer, cx), language.strings, identity)?;
    let tray = Rc::new(tray);
    let hotkey_status = tray.set_hotkey(settings.shortcut);
    cx.set_global(HotkeyState(hotkey_status));
    let (recording_changes, recorded) = async_channel::unbounded();
    let (overlay_changes, overlays) = async_channel::unbounded();
    let flyout = cx.new(|cx| {
        let for_rect = tray.clone();
        Flyout::new(
            mixer.clone(),
            FlyoutOptions {
                pinned: options.show,
                on_settings: options.settings,
                timings: options.timings,
            },
            move || for_rect.icon_rect(),
            move |recording| {
                // Only fails at shutdown.
                let _ = recording_changes.try_send(recording);
            },
            move |overlay| {
                // Only fails at shutdown.
                let _ = overlay_changes.try_send(overlay);
            },
            cx,
        )
    });

    let for_updates = flyout.clone();
    new_versions.update(cx, |updates, cx| {
        updates.check_automatically(move |cx| for_updates.read(cx).is_closed(), cx);
    });

    let (theme_changes, changed_themes) = async_channel::unbounded();
    let watcher = ThemeWatcher::start_from(system, move |system| {
        // Runs on the watcher's thread; only fails at shutdown.
        let _ = theme_changes.try_send(system);
    });
    if let Err(error) = &watcher {
        // The tray window's own notifications still cover most changes.
        eprintln!("earrust: could not watch the Windows theme: {error}");
    }

    let shell = cx.new(|cx| {
        cx.observe(&preferences, |shell: &mut Shell, preferences, cx| {
            shell.adopt_settings(preferences.read(cx).settings(), cx);
        })
        .detach();
        cx.subscribe(&new_versions, |shell: &mut Shell, _, _: &Relaunched, cx| {
            shell.quitting = true;
            shell.leave(cx);
        })
        .detach();
        cx.spawn(async move |shell, cx| {
            while let Ok(system) = changed_themes.recv().await {
                if shell
                    .update(cx, |shell, cx| shell.adopt_system(&system, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.observe(&mixer, |shell: &mut Shell, _, cx| shell.refresh_tray(cx))
            .detach();
        cx.spawn(async move |shell, cx| {
            while let Ok(update) = updates.recv().await {
                let applied = shell.update(cx, |shell, cx| {
                    shell.mixer.update(cx, |mixer, cx| {
                        if mixer.apply(update) {
                            cx.notify();
                        }
                    });
                });
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |shell, cx| {
            while let Ok(event) = events.recv().await {
                if shell
                    .update(cx, |shell, cx| shell.on_tray(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |shell, cx| {
            while let Ok(recording) = recorded.recv().await {
                if shell
                    .update(cx, |shell, cx| shell.on_recording(recording, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |shell, cx| {
            while let Ok(overlay) = overlays.recv().await {
                if shell
                    .update(cx, |shell, _| shell.tray.set_overlay(overlay))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        if options.cycle_theme {
            cx.spawn(async move |shell, cx| {
                loop {
                    cx.background_executor().timer(CYCLE_INTERVAL).await;
                    let flipped = shell.update(cx, |shell, cx| {
                        shell.theme.flip_mode();
                        shell.adopt_theme(cx);
                    });
                    if flipped.is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        Shell {
            fixed_language: options.language,
            theme,
            _watcher: watcher.ok(),
            mixer,
            flyout: flyout.clone(),
            tray,
            preferences: preferences.clone(),
            recording_shortcut: false,
            updates: new_versions,
            ending,
            quitting: false,
            wheel: WheelSteps::default(),
        }
    });
    cx.set_global(ShellHandle(shell));
    if options.show {
        flyout.update(cx, |flyout, cx| flyout.open(cx));
    }
    Ok(())
}

/// Asks Windows again for the global shortcut if it was refused. Call this when
/// there is reason to look: when somebody who had it has ended, or when the user
/// is about to see whether it works. Nothing repeats it.
pub fn retry_shortcut(cx: &mut App) {
    // Later, since the shell itself may be what the call comes from.
    cx.defer(|cx| {
        let Some(shell) = cx.try_global::<ShellHandle>().map(|it| it.0.clone()) else {
            return;
        };
        shell.update(cx, |shell, cx| {
            let status = shell.tray.retry_hotkey();
            shell.report_hotkey(status, cx);
        });
    });
}

impl Shell {
    fn on_tray(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        // Another start may still ask for the flyout: it is too late for that.
        if self.quitting {
            return;
        }
        match event {
            TrayEvent::Press => {
                self.flyout.update(cx, |flyout, _| flyout.press_icon());
                // The click is only complete when the button is up again.
                self.expect_click(cx);
            }
            TrayEvent::Click => self.flyout.update(cx, |flyout, cx| flyout.click_icon(cx)),
            TrayEvent::Show => self.flyout.update(cx, |flyout, cx| flyout.open(cx)),
            TrayEvent::Hotkey => {
                self.prefetch_icons(cx);
                self.flyout
                    .update(cx, |flyout, cx| flyout.toggle_hotkey(cx));
            }
            TrayEvent::OverlayOutsideClick => {
                self.flyout.update(cx, |flyout, cx| flyout.close(cx));
            }
            TrayEvent::Hover => self.expect_click(cx),
            TrayEvent::Wheel(notches) => {
                if let Some(delta) = self.wheel.push(notches) {
                    self.nudge_default_device(delta, cx);
                }
            }
            TrayEvent::Menu(MenuChoice::SoundSettings) => platform::open_sound_settings(cx),
            TrayEvent::Menu(MenuChoice::Quit) => self.quit(cx),
            TrayEvent::EnvironmentChanged => {
                // Usually the watcher was faster and nothing is left to do.
                self.adopt_system(&SystemTheme::read(), cx);
                self.flyout.update(cx, |flyout, _| flyout.reposition());
            }
        }
    }

    /// The user wants the app to end, and nothing to run afterwards. Not even
    /// the new version that may be about to take over.
    fn quit(&mut self, cx: &mut Context<Self>) {
        self.quitting = true;
        self.ending.quit_by_user();
        let Some(over) = self.updates.update(cx, |it, _| it.quit()) else {
            self.leave(cx);
            return;
        };
        self.tray.remove();
        self.flyout.update(cx, |flyout, cx| flyout.close(cx));
        cx.spawn(async move |shell, cx| {
            let timer = cx.background_executor().clone();
            // An answer is an error too: the channel closes.
            let _ = over.recv().with_timeout(QUIT_PATIENCE, &timer).await;
            let _ = shell.update(cx, |shell, cx| shell.leave(cx));
        })
        .detach();
    }

    fn leave(&self, cx: &App) {
        self.tray.remove();
        cx.quit();
    }

    fn nudge_default_device(&self, delta: f32, cx: &mut Context<Self>) {
        let changed = self.mixer.update(cx, |mixer, cx| {
            let Some(device) = mixer.default_device(Flow::Output) else {
                return false;
            };
            let target = Target::Device {
                device: device.id.clone(),
            };
            mixer.change_volume(&target, Change::By(delta), cx)
        });
        if changed {
            VolumeSound::follow(Adjustment::Step, cx);
        }
    }

    fn expect_click(&self, cx: &App) {
        self.flyout.read(cx).prepare();
        self.prefetch_icons(cx);
    }

    /// Has the icons ready by the time the flyout opens.
    fn prefetch_icons(&self, cx: &App) {
        let size = AppRow::icon_pixels(taskbar::dpi() as f32 / 96.0);
        let outputs = self.mixer.read(cx).devices(Flow::Output);
        let apps = outputs.iter().flat_map(|device| &device.apps);
        for app in apps.filter(|app| !app.is_system_sounds) {
            Icons::identity(app.exe_path.as_deref(), &app.pids, size, cx);
        }
    }

    fn on_recording(&mut self, recording: bool, cx: &mut Context<Self>) {
        if self.recording_shortcut != recording {
            self.recording_shortcut = recording;
            self.sync_hotkey(self.preferences.read(cx).settings().shortcut, cx);
        }
    }

    fn sync_hotkey(&self, shortcut: Option<crate::hotkey::Hotkey>, cx: &mut Context<Self>) {
        let wanted = (!self.recording_shortcut).then_some(shortcut).flatten();
        let status = self.tray.set_hotkey(wanted);
        self.report_hotkey(status, cx);
    }

    fn report_hotkey(&self, status: HotkeyStatus, cx: &mut Context<Self>) {
        if cx.global::<HotkeyState>().0 != status {
            cx.set_global(HotkeyState(status));
        }
    }

    fn adopt_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        let language = language(self.fixed_language, settings);
        cx.set_global(ActiveLanguage(language));
        self.tray.set_strings(language.strings);
        self.theme.set_animations(settings.animations);
        self.sync_hotkey(settings.shortcut, cx);
        self.mixer
            .update(cx, |mixer, cx| mixer.set_boost(settings.boost, cx));
        self.adopt_theme(cx);
    }

    fn adopt_system(&mut self, system: &SystemTheme, cx: &mut Context<Self>) {
        if self.theme.update(system.into()).is_some() {
            self.adopt_theme(cx);
        }
    }

    fn adopt_theme(&self, cx: &mut Context<Self>) {
        install_theme(&self.theme, cx);
        self.refresh_tray(cx);
    }

    fn refresh_tray(&self, cx: &App) {
        self.tray.set_face(face(&self.mixer, cx));
    }
}

/// A language forced by the command line wins over the setting.
fn language(fixed: Option<&'static Translation>, settings: Settings) -> &'static Translation {
    fixed.unwrap_or_else(|| settings.language.resolve(locale::ui_language()))
}

/// The real startup setting is reserved for real use.
fn autostart(source: Source) -> Box<dyn Autostart> {
    if source == Source::System {
        match RunKey::for_current_exe() {
            Ok(key) => return Box::new(key),
            Err(error) => eprintln!("earrust: cannot start with Windows: {error:#}"),
        }
    }
    Box::new(PretendAutostart::default())
}

/// Makes the current theme visible to everything that reads it.
fn install_theme(source: &ThemeSource, cx: &mut App) {
    let theme = source.theme();
    menu::set_mode(theme.taskbar_mode);
    cx.set_reduce_motion(theme.reduce_motion);
    Icons::set_light(theme.mode == Mode::Light && !theme.high_contrast, cx);
    cx.set_global(theme);
}

/// What the tray icon should show for the default device.
fn face(mixer: &Entity<Mixer>, cx: &App) -> TrayFace {
    let color = cx.global::<crate::theme::Theme>().color.tray_icon;
    let device = mixer.read(cx).default_device(Flow::Output);
    let state = device.map(|device| (device.volume, device.muted));
    let tooltip = device.map_or_else(
        || "EarRust".to_owned(),
        |device| {
            format!(
                "EarRust \u{2014} {}: {}%",
                device.name,
                earrust_core::volume::to_percent(device.volume)
            )
        },
    );
    TrayFace {
        speaker: Speaker::for_state(state),
        color,
        tooltip,
    }
}
