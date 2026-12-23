//! Where the sound of an app goes. Windows keeps that for each process, but
//! people think of apps, which may have several.

use earrust_core::{AppInfo, Snapshot};

use super::bridge::Failure;

/// An app on one of the devices it plays on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRef {
    pub device: String,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Along with the default output, whichever that is.
    Default,
    /// Always to this device.
    Device(String),
}

impl Route {
    /// Stands for the route in a list. No device has an empty id.
    pub fn id(&self) -> &str {
        match self {
            Self::Default => "",
            Self::Device(id) => id,
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id.is_empty() {
            Self::Default
        } else {
            Self::Device(id.to_owned())
        }
    }

    pub fn device(&self) -> Option<&str> {
        match self {
            Self::Default => None,
            Self::Device(id) => Some(id),
        }
    }
}

impl From<Option<String>> for Route {
    fn from(device: Option<String>) -> Self {
        device.map_or(Self::Default, Self::Device)
    }
}

/// The processes that can be sent somewhere. Windows gives 0 for sound that
/// does not belong to a single one, and that always follows the default.
fn sendable(app: &AppInfo) -> impl Iterator<Item = u32> {
    let pids = app.pids.iter().copied().filter(|pid| *pid != 0);
    pids.filter(|_| !app.is_system_sounds)
}

pub fn is_routable(app: &AppInfo) -> bool {
    sendable(app).next().is_some()
}

/// The processes of an app that is there and can be sent somewhere.
pub fn processes(snapshot: &Snapshot, app: &AppRef) -> Option<Vec<u32>> {
    let device = snapshot.devices.iter().find(|d| d.id == app.device)?;
    let found = device.apps.iter().find(|a| a.key == app.app)?;
    is_routable(found).then(|| sendable(found).collect())
}

/// Does the same with every process. One that fails, perhaps because it has
/// just ended, does not keep the others from it; only all of them do.
pub fn pin_all(
    pids: &[u32],
    mut pin: impl FnMut(u32) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let mut result = Err(Failure::Rejected);
    for &pid in pids {
        match pin(pid) {
            Ok(()) => result = Ok(()),
            Err(Failure::Rejected) => {}
            Err(Failure::Stopped) => return Err(Failure::Stopped),
        }
    }
    result
}

/// Where all processes go together. `None` if they go separate ways, or if
/// one of them does not tell.
pub fn common(
    pids: &[u32],
    mut route: impl FnMut(u32) -> Result<Route, Failure>,
) -> Result<Option<Route>, Failure> {
    let mut common = None;
    for &pid in pids {
        let route = match route(pid) {
            Ok(route) => route,
            Err(Failure::Rejected) => return Ok(None),
            Err(Failure::Stopped) => return Err(Failure::Stopped),
        };
        match &common {
            Some(other) if *other != route => return Ok(None),
            _ => common = Some(route),
        }
    }
    Ok(common)
}

#[cfg(test)]
mod tests {
    use earrust_core::{AppInfo, DeviceInfo, Flow, FormFactor, SessionState};

    use super::*;

    fn to(device: &str) -> Route {
        Route::Device(device.into())
    }

    #[test]
    fn every_route_has_an_id_of_its_own() {
        for route in [Route::Default, to("d")] {
            assert_eq!(Route::from_id(route.id()), route);
            assert_eq!(Route::from(route.device().map(str::to_owned)), route);
        }
    }

    #[test]
    fn one_failing_process_does_not_stop_the_others() {
        let run = |failing: &[u32], failure| {
            let mut pinned = Vec::new();
            let result = pin_all(&[1, 2, 3], |pid| {
                if failing.contains(&pid) {
                    return Err(failure);
                }
                pinned.push(pid);
                Ok(())
            });
            (result, pinned)
        };
        let rejected = Failure::Rejected;
        assert_eq!(run(&[], rejected), (Ok(()), vec![1, 2, 3]));
        assert_eq!(run(&[1], rejected), (Ok(()), vec![2, 3]));
        assert_eq!(run(&[3], rejected), (Ok(()), vec![1, 2]));
        assert_eq!(run(&[1, 2, 3], rejected), (Err(rejected), vec![]));
        assert_eq!(pin_all(&[], |_| Ok(())), Err(rejected), "nothing was done");
        // Without an engine there is no point in going on.
        let stopped = Failure::Stopped;
        assert_eq!(run(&[2], stopped), (Err(stopped), vec![1]));
    }

    #[test]
    fn only_processes_that_agree_have_a_common_route() {
        let ask = |routes: &[Result<Route, Failure>]| {
            let pids: Vec<u32> = (0..).take(routes.len()).collect();
            common(&pids, |pid| routes[pid as usize].clone())
        };
        assert_eq!(ask(&[Ok(to("a")), Ok(to("a"))]), Ok(Some(to("a"))));
        assert_eq!(ask(&[Ok(Route::Default)]), Ok(Some(Route::Default)));
        assert_eq!(ask(&[Ok(to("a")), Ok(to("b"))]), Ok(None));
        assert_eq!(ask(&[Ok(Route::Default), Ok(to("a"))]), Ok(None));
        assert_eq!(ask(&[Ok(to("a")), Err(Failure::Rejected)]), Ok(None));
        assert_eq!(ask(&[]), Ok(None));
        assert_eq!(ask(&[Err(Failure::Stopped)]), Err(Failure::Stopped));
    }

    #[test]
    fn processes_are_those_of_the_app_on_that_output() {
        let app = |key: &str, pids: &[u32]| AppInfo {
            key: key.into(),
            display_name: key.into(),
            exe_path: None,
            pids: pids.into(),
            volume: 1.0,
            muted: false,
            state: SessionState::Active,
            is_system_sounds: key == "system",
            session_count: 1,
        };
        let device = |id: &str, flow, apps| DeviceInfo {
            id: id.into(),
            name: id.into(),
            volume: 1.0,
            muted: false,
            flow,
            is_default: false,
            is_default_communications: false,
            form_factor: FormFactor::Speakers,
            apps,
        };
        let snapshot = Snapshot {
            devices: vec![
                device("a", Flow::Output, vec![app("x", &[1, 2])]),
                device(
                    "b",
                    Flow::Output,
                    vec![
                        app("x", &[3]),
                        app("system", &[4]),
                        app("n", &[0]),
                        app("p", &[0, 5]),
                    ],
                ),
            ],
            inputs: vec![device("m", Flow::Input, vec![app("x", &[4])])],
        };
        let find = |device: &str, app: &str| {
            let app = AppRef {
                device: device.into(),
                app: app.into(),
            };
            processes(&snapshot, &app)
        };
        assert_eq!(find("a", "x"), Some(vec![1, 2]));
        assert_eq!(find("b", "x"), Some(vec![3]));
        assert_eq!(find("b", "system"), None);
        assert_eq!(find("b", "n"), None, "belongs to no process");
        assert_eq!(find("b", "p"), Some(vec![5]));
        assert_eq!(find("m", "x"), None, "only outputs can be chosen");
        assert_eq!(find("a", "y"), None);
        assert_eq!(find("c", "x"), None);
    }
}
