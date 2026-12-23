//! Writes the icon of every app that holds an audio session to PNG files.
//!
//! Usage: `dump <output directory> [pid or exe path]...`

use std::error::Error;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Instant;

use earrust_core::AudioEngine;
use earrust_icons::{AppIcon, icon_for_exe, icon_from_resource, lookup_process};

const SIZES: [u32; 3] = [20, 32, 48];
const RESOURCES: [&str; 6] = [
    r"%SystemRoot%\system32\mmres.dll,-3010",
    r"%SystemRoot%\system32\mmres.dll,-3011",
    r"%SystemRoot%\system32\mmres.dll,-3012",
    r"%SystemRoot%\system32\mmres.dll,-3014",
    r"%SystemRoot%\system32\mmres.dll,0",
    r"%SystemRoot%\system32\mmres.dll,-1",
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let out = PathBuf::from(args.next().ok_or("usage: dump <output directory> [pid or exe path]...")?);
    std::fs::create_dir_all(&out)?;

    let (engine, _events) = AudioEngine::start()?;
    let snapshot = engine.snapshot()?;
    let mut seen = Vec::new();
    for app in snapshot.devices.iter().flat_map(|device| &device.apps) {
        if app.is_system_sounds || seen.contains(&app.key) {
            continue;
        }
        seen.push(app.key.clone());
        println!("\n{} (session name), pids {:?}", app.display_name, app.pids);
        dump_process(&out, app.pids.first().copied().unwrap_or(0), app.exe_path.as_deref())?;
    }

    for arg in args {
        let text = arg.to_string_lossy();
        println!("\nextra: {text}");
        match text.parse() {
            Ok(pid) => dump_process(&out, pid, None)?,
            Err(_) => {
                // As if the process had already ended.
                dump_process(&out, 0, Some(Path::new(&arg)))?;
                for size in SIZES {
                    let start = Instant::now();
                    let icon = icon_for_exe(Path::new(&arg), size);
                    let name = Path::new(&arg).file_stem().unwrap_or_default().to_string_lossy();
                    report(&out, &format!("exe-{name}-{size}"), icon.as_ref(), start)?;
                }
            }
        }
    }

    println!("\nresources");
    for spec in RESOURCES {
        for size in SIZES {
            let start = Instant::now();
            let icon = icon_from_resource(spec, size);
            let id = spec.rsplit(',').next().unwrap_or_default();
            report(&out, &format!("mmres{id}-{size}"), icon.as_ref(), start)?;
        }
    }
    Ok(())
}

fn dump_process(out: &Path, pid: u32, exe_path: Option<&Path>) -> Result<(), Box<dyn Error>> {
    for size in SIZES {
        for light in [false, true] {
            let start = Instant::now();
            let app = lookup_process(pid, exe_path, size, light);
            if light && !app.is_packaged {
                continue;
            }
            let name = app.display_name.as_deref().unwrap_or("unknown");
            let theme = if light { "light" } else { "dark" };
            let elapsed = start;
            print!("  {name:?} packaged={} {theme}", app.is_packaged);
            let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            report(out, &format!("{safe}-{pid}-{theme}-{size}"), app.icon.as_ref(), elapsed)?;
        }
    }
    Ok(())
}

/// Prints one line and writes the icon, if any, as a PNG.
fn report(out: &Path, name: &str, icon: Option<&AppIcon>, start: Instant) -> Result<(), Box<dyn Error>> {
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    let Some(icon) = icon else {
        println!("  {name}: no icon, {elapsed:.1} ms");
        return Ok(());
    };
    println!("  {name}: {}x{}, {elapsed:.1} ms", icon.width, icon.height);
    let file = BufWriter::new(std::fs::File::create(out.join(format!("{name}.png")))?);
    let mut encoder = png::Encoder::new(file, icon.width, icon.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&icon.rgba)?;
    Ok(())
}
