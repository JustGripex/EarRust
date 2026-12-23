//! Prints the current Windows appearance settings, then every change.
//!
//! Usage: `cargo run -p earrust-theme --example watch -- [seconds]` (default 20).

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use earrust_theme::color::{contrast_ratio, readable_text_on};
use earrust_theme::{Rgba, SystemTheme, ThemeWatcher};

fn print_theme(theme: &SystemTheme) {
    let swatch = |name: &str, color: Rgba| {
        let text = readable_text_on(color);
        println!("    {name:<15} {color}  (text {text}, {:.1}:1)", contrast_ratio(text, color));
    };
    println!("  app mode             {:?}", theme.app_mode);
    println!("  system mode          {:?}", theme.system_mode);
    println!("  accent on surfaces   {}", theme.accent_on_surfaces);
    println!("  transparency effects {}", theme.transparency_effects);
    println!("  animations enabled   {}", theme.animations_enabled);
    println!("  text scale           {:.2}", theme.text_scale);
    println!("  accent palette");
    let accent = &theme.accent;
    swatch("light3", accent.light3);
    swatch("light2", accent.light2);
    swatch("light1", accent.light1);
    swatch("accent", accent.accent);
    swatch("dark1", accent.dark1);
    swatch("dark2", accent.dark2);
    swatch("dark3", accent.dark3);
    match &theme.high_contrast {
        None => println!("  contrast theme       off"),
        Some(colors) => {
            println!("  contrast theme       on");
            swatch("window", colors.window);
            swatch("window text", colors.window_text);
            swatch("highlight", colors.highlight);
            swatch("highlight text", colors.highlight_text);
            swatch("button face", colors.button_face);
            swatch("button text", colors.button_text);
            swatch("gray text", colors.gray_text);
            swatch("hotlight", colors.hotlight);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seconds = match std::env::args().nth(1) {
        Some(text) => text.parse()?,
        None => 20,
    };

    let initial = SystemTheme::read();
    println!("Current theme:");
    print_theme(&initial);

    let (tx, rx) = channel();
    let watcher = ThemeWatcher::start_from(initial, move |theme| {
        // The receiver is gone only while the program exits.
        let _ = tx.send(theme);
    })?;
    println!("Watching for {seconds} s; change something in Settings > Personalization.");

    let started = Instant::now();
    let duration = Duration::from_secs(seconds);
    let mut changes = 0;
    // Ends with a timeout error once the time is up.
    while let Ok(theme) = rx.recv_timeout(duration.saturating_sub(started.elapsed())) {
        changes += 1;
        println!("Change {changes} after {:.1} s:", started.elapsed().as_secs_f32());
        print_theme(&theme);
    }
    drop(watcher);
    println!("Done, {changes} change(s) seen.");
    Ok(())
}
