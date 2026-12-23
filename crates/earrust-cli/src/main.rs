//! Command-line front end for the EarRust audio engine. It exists to exercise
//! the core crate before the graphical app is built.

use std::process::ExitCode;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use earrust_core::volume::{from_percent, to_percent};
use earrust_core::{AppInfo, AudioEngine, DeviceInfo, Flow, SessionState, Snapshot};

const USAGE: &str = "\
EarRust audio engine CLI

USAGE:
    earrust-cli list                          Show outputs and inputs with their apps;
                                              `*` is the default, `c` the default
                                              for communications
    earrust-cli peaks [samples] [device]      Print peak meters (default 10 samples),
                                              for one device or for all outputs
    earrust-cli watch [seconds]               Print change events (default 30 s)
    earrust-cli stress <app> [iterations]     Check that rapid volume sets on an idle
                                              app never read back stale (default 200);
                                              only lowers it by up to 5 points and
                                              restores the original level
    earrust-cli device-volume <device> <0-100>
    earrust-cli device-mute <device> <on|off>
    earrust-cli app-volume <app> <0-100>
    earrust-cli app-mute <app> <on|off>
    earrust-cli default <device>              Make a device the default of its flow
    earrust-cli default-comms <device>        Same, but only for communications
    earrust-cli route <app>                   Show which device an app is pinned to
    earrust-cli route <app> <device|default>  Pin an app to a device

<device> and <app> match a case-insensitive part of the name; use `.` for the
default device. Outputs are searched unless the query starts with `in:`, as in
`in:.` or `in:headset`.";

type CliResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> CliResult {
    match args {
        ["list"] => list(),
        ["peaks"] => peaks(10, None),
        ["peaks", samples] => peaks(samples.parse()?, None),
        ["peaks", samples, device] => peaks(samples.parse()?, Some(device)),
        ["watch"] => watch(30),
        ["watch", seconds] => watch(seconds.parse()?),
        ["stress", app] => stress(app, 200),
        ["stress", app, iterations] => stress(app, iterations.parse()?),
        ["device-volume", device, percent] => {
            let (engine, snapshot) = start()?;
            let device = find_device(&snapshot, device)?;
            engine.set_device_volume(&device.id, from_percent(parse_percent(percent)?))?;
            println!("{}: volume set to {percent}%", device.name);
            Ok(())
        }
        ["device-mute", device, state] => {
            let (engine, snapshot) = start()?;
            let device = find_device(&snapshot, device)?;
            engine.set_device_mute(&device.id, parse_switch(state)?)?;
            println!("{}: mute {state}", device.name);
            Ok(())
        }
        ["app-volume", app, percent] => {
            let (engine, snapshot) = start()?;
            let (device, app) = find_app(&snapshot, app)?;
            engine.set_app_volume(&device.id, &app.key, from_percent(parse_percent(percent)?))?;
            println!("{} on {}: volume set to {percent}%", app.display_name, device.name);
            Ok(())
        }
        ["app-mute", app, state] => {
            let (engine, snapshot) = start()?;
            let (device, app) = find_app(&snapshot, app)?;
            engine.set_app_mute(&device.id, &app.key, parse_switch(state)?)?;
            println!("{} on {}: mute {state}", app.display_name, device.name);
            Ok(())
        }
        ["default", device] => {
            let (engine, snapshot) = start()?;
            let device = find_device(&snapshot, device)?;
            engine.set_default_device(&device.id)?;
            println!("{} is now the default device", device.name);
            Ok(())
        }
        ["default-comms", device] => {
            let (engine, snapshot) = start()?;
            let device = find_device(&snapshot, device)?;
            engine.set_default_communications_device(&device.id)?;
            println!("{} is now the default device for communications", device.name);
            Ok(())
        }
        ["route", app] => {
            let (engine, snapshot) = start()?;
            let (_, app) = find_app(&snapshot, app)?;
            for &pid in &app.pids {
                let target = match engine.app_route(pid)? {
                    Some(id) => snapshot.device(&id).map_or(id.clone(), |d| d.name.clone()),
                    None => "system default".to_owned(),
                };
                println!("{} (pid {pid}) -> {target}", app.display_name);
            }
            Ok(())
        }
        ["route", app, device] => {
            let (engine, snapshot) = start()?;
            let (_, app) = find_app(&snapshot, app)?;
            let target = if device.eq_ignore_ascii_case("default") { None } else { Some(find_device(&snapshot, device)?) };
            for &pid in &app.pids {
                engine.route_app(pid, target.map(|d| d.id.as_str()))?;
            }
            println!("{} -> {}", app.display_name, target.map_or("system default", |d| d.name.as_str()));
            Ok(())
        }
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    }
}

fn start() -> CliResult<(AudioEngine, Snapshot)> {
    let (engine, _events) = AudioEngine::start()?;
    let snapshot = engine.snapshot()?;
    Ok((engine, snapshot))
}

fn list() -> CliResult {
    let (_engine, snapshot) = start()?;
    println!("Outputs");
    print_devices(&snapshot.devices);
    println!("\nInputs");
    print_devices(&snapshot.inputs);
    Ok(())
}

fn print_devices(devices: &[DeviceInfo]) {
    if devices.is_empty() {
        println!("   none active");
    }
    for device in devices {
        println!(
            "{}{} {}  <{:?}>  {:>3}%{}",
            if device.is_default { "*" } else { " " },
            if device.is_default_communications { "c" } else { " " },
            device.name,
            device.form_factor,
            to_percent(device.volume),
            if device.muted { "  [muted]" } else { "" },
        );
        for app in &device.apps {
            println!(
                "    {:<32} {:>3}%  {}{}{}",
                truncate(&app.display_name, 32),
                to_percent(app.volume),
                match (app.state, device.flow) {
                    (SessionState::Active, Flow::Output) => "playing",
                    (SessionState::Active, Flow::Input) => "recording",
                    (SessionState::Inactive, _) => "idle",
                },
                if app.muted { "  [muted]" } else { "" },
                if app.session_count > 1 { format!("  ({} sessions)", app.session_count) } else { String::new() },
            );
        }
    }
}

fn peaks(samples: u32, device: Option<&str>) -> CliResult {
    let (engine, snapshot) = start()?;
    let only = device.map(|query| find_device(&snapshot, query)).transpose()?;
    for _ in 0..samples {
        let peaks = match only {
            Some(device) => vec![engine.peaks_for(&device.id)?],
            None => engine.peaks()?,
        };
        for peak in peaks {
            let Some(device) = snapshot.device(&peak.device_id) else { continue };
            println!("{:<40} {}", truncate(&device.name, 40), meter(peak.left, peak.right));
            for app_peak in &peak.apps {
                let name = device.apps.iter().find(|a| a.key == app_peak.key).map_or("?", |a| a.display_name.as_str());
                println!("    {:<36} {}", truncate(name, 36), meter(app_peak.left, app_peak.right));
            }
        }
        println!();
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn watch(seconds: u64) -> CliResult {
    let (_engine, events) = AudioEngine::start()?;
    println!("Watching audio events for {seconds} s...");
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(event) => println!("{event:?}"),
            Err(RecvTimeoutError::Timeout) => return Ok(()),
            Err(RecvTimeoutError::Disconnected) => return Err("audio engine stopped".into()),
        }
    }
}

/// How far below the original level each step of the burst goes, in points.
const STRESS_STEPS: [u8; 6] = [3, 1, 4, 2, 5, 3];
/// How long the cached value is observed after a burst; late notifications
/// arrive well within this time.
const SETTLE_TIME: Duration = Duration::from_millis(1500);

/// Puts an app's volume back when dropped, so every way out of the stress run
/// leaves the machine as it was.
struct RestoreVolume<'a> {
    engine: &'a AudioEngine,
    device_id: &'a str,
    app_key: &'a str,
    original: f32,
}

impl RestoreVolume<'_> {
    fn restore(&self) -> earrust_core::Result<()> {
        self.engine.set_app_volume(self.device_id, self.app_key, self.original)
    }
}

impl Drop for RestoreVolume<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.restore() {
            eprintln!("could not restore the volume to {}: {e}", self.original);
        }
    }
}

/// Fires a burst of volume sets and checks that notifications caused by the
/// earlier ones never overwrite the last value.
fn stress(query: &str, iterations: usize) -> CliResult {
    let (engine, snapshot) = start()?;
    let (device, app) = find_app(&snapshot, query)?;
    if device.flow == Flow::Input {
        return Err(earrust_core::Error::InputAppControl.into());
    }
    if app.state != SessionState::Inactive {
        return Err(format!("{} is playing; pick an idle app", app.display_name).into());
    }
    let lowest_step = f32::from(STRESS_STEPS.into_iter().max().unwrap_or(0)) / 100.0;
    if app.volume <= lowest_step {
        return Err(format!("{} is too quiet to lower any further", app.display_name).into());
    }
    println!("{} on {}: original {:.4}", app.display_name, device.name, app.volume);

    let restore = RestoreVolume { engine: &engine, device_id: &device.id, app_key: &app.key, original: app.volume };
    let mut last = app.volume;
    let mut stale_in_burst = 0;
    let burst = Instant::now();
    for step in STRESS_STEPS.into_iter().cycle().take(iterations) {
        last = app.volume - f32::from(step) / 100.0;
        engine.set_app_volume(&device.id, &app.key, last)?;
        // Echoes trail the sets by a moment, so the read-back in between is
        // where a stale one shows.
        if cached_volume(&engine, &device.id, &app.key)? != last {
            stale_in_burst += 1;
        }
    }
    println!("{iterations} sets in {:.1?}, {stale_in_burst} stale read-backs", burst.elapsed());
    let after_burst = observe(&engine, &device.id, &app.key, last)?;

    restore.restore()?;
    println!("restored to {:.4}", app.volume);
    let after_restore = observe(&engine, &device.id, &app.key, app.volume)?;

    if stale_in_burst + after_burst + after_restore == 0 {
        println!("PASS");
        Ok(())
    } else {
        Err("the cached volume deviated from the last value set".into())
    }
}

/// Polls the cached volume for [`SETTLE_TIME`] and counts the snapshots that
/// differ from `expected`.
fn observe(engine: &AudioEngine, device_id: &str, app_key: &str, expected: f32) -> CliResult<usize> {
    let begin = Instant::now();
    let (mut reads, mut stale) = (0, 0);
    while begin.elapsed() < SETTLE_TIME {
        let volume = cached_volume(engine, device_id, app_key)?;
        reads += 1;
        if volume != expected {
            if stale == 0 {
                println!("  first stale read after {:.1?}: {volume:.4}", begin.elapsed());
            }
            stale += 1;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("  expected {expected:.4}: {reads} reads, {stale} stale");
    Ok(stale)
}

/// The volume the engine currently reports for an app.
fn cached_volume(engine: &AudioEngine, device_id: &str, app_key: &str) -> CliResult<f32> {
    let snapshot = engine.snapshot()?;
    let app = snapshot.device(device_id).and_then(|d| d.apps.iter().find(|a| a.key == app_key));
    app.map(|a| a.volume).ok_or_else(|| "the app went away during the test".into())
}

/// Picks the device list a query addresses and strips the `in:` prefix.
fn scope<'a, 'q>(snapshot: &'a Snapshot, query: &'q str) -> (&'a [DeviceInfo], &'q str) {
    match query.strip_prefix("in:") {
        Some(rest) => (&snapshot.inputs, rest),
        None => (&snapshot.devices, query),
    }
}

fn find_device<'a>(snapshot: &'a Snapshot, query: &str) -> CliResult<&'a DeviceInfo> {
    let (devices, name) = scope(snapshot, query);
    let found = if name == "." {
        devices.iter().find(|d| d.is_default)
    } else {
        let name = name.to_lowercase();
        devices.iter().find(|d| d.name.to_lowercase().contains(&name))
    };
    found.ok_or_else(|| format!("no device matches `{query}`").into())
}

fn find_app<'a>(snapshot: &'a Snapshot, query: &str) -> CliResult<(&'a DeviceInfo, &'a AppInfo)> {
    let (devices, name) = scope(snapshot, query);
    let name = name.to_lowercase();
    devices
        .iter()
        .flat_map(|d| d.apps.iter().map(move |a| (d, a)))
        .find(|(_, a)| a.display_name.to_lowercase().contains(&name))
        .ok_or_else(|| format!("no app matches `{query}`").into())
}

fn parse_percent(text: &str) -> CliResult<u8> {
    match text.parse::<u8>() {
        Ok(value) if value <= 100 => Ok(value),
        _ => Err(format!("`{text}` is not a volume between 0 and 100").into()),
    }
}

fn parse_switch(text: &str) -> CliResult<bool> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("expected `on` or `off`, got `{text}`").into()),
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut cut: String = text.chars().take(max_chars - 1).collect();
        cut.push('…');
        cut
    }
}

/// Renders a stereo peak pair as two 20-cell text bars.
fn meter(left: f32, right: f32) -> String {
    let bar = |value: f32| {
        let filled = (value.clamp(0.0, 1.0) * 20.0).round() as usize;
        format!("{}{}", "#".repeat(filled), "-".repeat(20 - filled))
    };
    format!("L {}  R {}", bar(left), bar(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, flow: Flow, is_default: bool) -> DeviceInfo {
        DeviceInfo {
            id: format!("{flow:?}/{name}"),
            name: name.into(),
            volume: 1.0,
            muted: false,
            flow,
            is_default,
            is_default_communications: false,
            form_factor: Default::default(),
            apps: Vec::new(),
        }
    }

    #[test]
    fn queries_address_one_flow() {
        let snapshot = Snapshot {
            devices: vec![device("Speakers", Flow::Output, true), device("Sonar Mic", Flow::Output, false)],
            inputs: vec![device("Sonar Mic", Flow::Input, false), device("Line In", Flow::Input, true)],
        };
        let find = |query| find_device(&snapshot, query).ok().map(|d| d.id.as_str());
        assert_eq!(find("."), Some("Output/Speakers"));
        assert_eq!(find("in:."), Some("Input/Line In"));
        assert_eq!(find("sonar"), Some("Output/Sonar Mic"));
        assert_eq!(find("in:sonar"), Some("Input/Sonar Mic"));
        assert_eq!(find("line"), None);
    }
}
