//! The list under the cards: the apps on the default output, then those on
//! other outputs grouped by device. Keeps track of what is on screen,
//! including rows that are just fading in or out.

use std::time::Instant;

use earrust_core::{AppInfo, DeviceInfo, FormFactor, SessionState};

use crate::engine::{AppRef, is_routable};
use crate::motion::{Easing, REVEAL, Tween};

/// Heading of the apps on an output that is not the default. Carries what is
/// needed to control the device without making it the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub device: String,
    pub name: String,
    pub form_factor: FormFactor,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Group(Group),
    App { device: String, app: AppInfo },
}

impl Item {
    /// What stays the same as long as it is the same row: ids only, since
    /// neither names nor apps are unique across devices.
    fn key(&self) -> (&str, Option<&str>) {
        match self {
            Self::Group(group) => (&group.device, None),
            Self::App { device, app } => (device, Some(&app.key)),
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    pub fn is_app(&self, app: &AppRef) -> bool {
        self.key() == (&app.device, Some(&app.app))
    }

    /// The app of the row if its sound can be sent elsewhere.
    pub fn routable(&self) -> Option<AppRef> {
        match self {
            Self::App { device, app } if is_routable(app) => Some(AppRef {
                device: device.clone(),
                app: app.key.clone(),
            }),
            _ => None,
        }
    }
}

/// Lays out the list. Other outputs only appear if there is something on them
/// worth showing; Windows keeps an idle entry for its own sounds on each.
pub fn arrange(outputs: &[DeviceInfo], default: Option<&str>) -> Vec<Item> {
    let apps = |device: &DeviceInfo, idle_system_sounds: bool| -> Vec<Item> {
        device
            .apps
            .iter()
            .filter(|app| {
                idle_system_sounds || !app.is_system_sounds || app.state == SessionState::Active
            })
            .map(|app| Item::App {
                device: device.id.clone(),
                app: app.clone(),
            })
            .collect()
    };
    let is_default = |device: &&DeviceInfo| Some(device.id.as_str()) == default;
    let mut items: Vec<Item> = outputs
        .iter()
        .filter(is_default)
        .flat_map(|device| apps(device, true))
        .collect();
    for device in outputs.iter().filter(|device| !is_default(device)) {
        let apps = apps(device, false);
        if !apps.is_empty() {
            items.push(Item::Group(Group {
                device: device.id.clone(),
                name: device.name.clone(),
                form_factor: device.form_factor,
                volume: device.volume,
                muted: device.muted,
            }));
            items.extend(apps);
        }
    }
    items
}

/// One item and how present it is.
pub struct Row<F> {
    pub item: Item,
    /// Per-row data that has to survive updates, such as the focus handle.
    pub data: F,
    /// 0 gone, 1 fully there.
    presence: Tween,
}

impl<F> Row<F> {
    pub fn presence(&self, now: Instant) -> f32 {
        self.presence.value(now)
    }

    pub fn is_leaving(&self) -> bool {
        self.presence.target() == 0.0
    }
}

/// The rows in display order.
pub struct Rows<F> {
    rows: Vec<Row<F>>,
}

impl<F> Rows<F> {
    pub fn new() -> Self {
        Self { rows: Vec::new() }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Row<F>> {
        self.rows.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Row<F>> {
        self.rows.iter_mut()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many apps there are, not counting those on the way out.
    pub fn app_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| !row.is_leaving() && matches!(row.item, Item::App { .. }))
            .count()
    }

    /// Replaces everything at once, without animation.
    pub fn reset(&mut self, items: Vec<Item>, now: Instant, mut data: impl FnMut() -> F) {
        self.rows = items
            .into_iter()
            .map(|item| Row {
                item,
                data: data(),
                presence: Tween::at(1.0, now),
            })
            .collect();
    }

    /// Adopts the current items; newcomers grow in and leavers shrink away in
    /// place. With `animate` off both happen at once.
    pub fn update(
        &mut self,
        items: Vec<Item>,
        animate: bool,
        now: Instant,
        mut data: impl FnMut() -> F,
    ) {
        let duration = if animate { REVEAL } else { Default::default() };
        // Leavers stay behind the neighbor they used to follow.
        let mut leavers: Vec<(Option<Item>, Row<F>)> = Vec::new();
        let mut old: Vec<Row<F>> = Vec::new();
        for mut row in std::mem::take(&mut self.rows) {
            if items.iter().any(|item| item.is_same(&row.item)) {
                old.push(row);
            } else {
                if !row.is_leaving() {
                    row.presence.animate_to(0.0, duration, Easing::Out, now);
                }
                leavers.push((old.last().map(|previous| previous.item.clone()), row));
            }
        }
        for item in items {
            let row = match old.iter().position(|row| row.item.is_same(&item)) {
                Some(position) => {
                    let mut row = old.swap_remove(position);
                    row.item = item;
                    if row.is_leaving() {
                        row.presence.animate_to(1.0, duration, Easing::Out, now);
                    }
                    row
                }
                None => {
                    let mut presence = Tween::at(0.0, now);
                    presence.animate_to(1.0, duration, Easing::Out, now);
                    Row {
                        item,
                        data: data(),
                        presence,
                    }
                }
            };
            self.rows.push(row);
        }
        for (after, row) in leavers.into_iter().rev() {
            let position = after
                .and_then(|item| self.rows.iter().position(|row| row.item.is_same(&item)))
                .map_or(0, |position| position + 1);
            self.rows.insert(position, row);
        }
        self.settle(now);
    }

    /// Drops rows that finished leaving; returns whether any motion is left.
    pub fn settle(&mut self, now: Instant) -> bool {
        self.rows
            .retain(|row| !row.is_leaving() || row.presence.is_running(now));
        self.rows.iter().any(|row| row.presence.is_running(now))
    }

    /// How many apps and headings the list is high, counting those on their
    /// way in or out in part.
    pub fn extent(&self, now: Instant) -> (f32, f32) {
        self.rows
            .iter()
            .fold((0.0, 0.0), |(apps, groups), row| match row.item {
                Item::App { .. } => (apps + row.presence(now), groups),
                Item::Group(_) => (apps, groups + row.presence(now)),
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use earrust_core::Flow;

    use super::*;

    fn app(key: &str) -> AppInfo {
        AppInfo {
            key: key.to_owned(),
            display_name: key.to_owned(),
            exe_path: None,
            // There is no process behind the sounds of Windows.
            pids: vec![u32::from(key != "system")],
            volume: 1.0,
            muted: false,
            state: SessionState::Inactive,
            is_system_sounds: key == "system",
            session_count: 1,
        }
    }

    fn output(id: &str, apps: &str) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: "Same name".into(),
            form_factor: FormFactor::Speakers,
            flow: Flow::Output,
            volume: 0.5,
            muted: false,
            is_default: false,
            is_default_communications: false,
            apps: apps.split_whitespace().map(app).collect(),
        }
    }

    /// Apps on a single device.
    fn apps(keys: &str) -> Vec<Item> {
        arrange(&[output("d", keys)], Some("d"))
    }

    fn text(item: &Item) -> String {
        match item.key() {
            (device, None) => format!("[{device}]"),
            (_, Some(app)) => app.to_owned(),
        }
    }

    fn order(rows: &Rows<()>) -> String {
        let items: Vec<_> = rows.iter().map(|row| text(&row.item)).collect();
        items.join(" ")
    }

    #[test]
    fn apps_on_other_outputs_are_grouped_by_device() {
        let mut outputs = vec![
            output("a", "system edge"),
            output("b", "system"),
            output("c", ""),
            output("d", "system edge steam"),
        ];
        let arranged = |outputs: &[DeviceInfo], default| {
            let items: Vec<_> = arrange(outputs, default).iter().map(text).collect();
            items.join(" ")
        };
        assert_eq!(
            arranged(&outputs, Some("a")),
            "system edge [d] edge steam",
            "no heading without apps, idle system sounds are not worth one"
        );
        assert_eq!(arranged(&outputs, Some("c")), "[a] edge [d] edge steam");
        assert_eq!(arranged(&outputs, Some("d")), "system edge steam [a] edge");
        outputs[1].apps[0].state = SessionState::Active;
        assert_eq!(
            arranged(&outputs, Some("a")),
            "system edge [b] system [d] edge steam"
        );
        assert_eq!(arranged(&[], None), "");
    }

    #[test]
    fn the_same_app_on_two_devices_is_two_rows() {
        let start = Instant::now();
        let outputs = |second: &str| {
            let devices = [output("a", "edge"), output("b", second)];
            arrange(&devices, Some("a"))
        };
        let mut rows = Rows::new();
        rows.reset(outputs("edge steam"), start, || ());
        assert_eq!(rows.app_count(), 3);
        assert_eq!(rows.extent(start), (3.0, 1.0));
        rows.update(outputs("steam"), true, start, || ());
        assert_eq!(order(&rows), "edge [b] edge steam");
        assert_eq!(rows.app_count(), 2, "one of them is leaving");
        rows.settle(start + REVEAL);
        assert_eq!(order(&rows), "edge [b] steam");
        // The heading leaves with the last app.
        rows.update(outputs(""), false, start + REVEAL, || ());
        assert_eq!(order(&rows), "edge");
    }

    #[test]
    fn all_apps_but_the_system_sounds_can_be_routed() {
        let rows = arrange(&[output("a", "system edge"), output("b", "edge")], None);
        let routable: Vec<_> = rows.iter().map(Item::routable).collect();
        let edge = |device: &str| {
            Some(AppRef {
                device: device.into(),
                app: "edge".into(),
            })
        };
        assert_eq!(routable, [None, edge("a"), None, edge("b")]);
        let app = edge("b").expect("just made");
        let same: Vec<_> = rows.iter().map(|item| item.is_app(&app)).collect();
        assert_eq!(same, [false, false, false, true]);

        // Windows does not always tell whose sound it is.
        let mut unknown = output("a", "edge");
        unknown.apps[0].pids = vec![0];
        assert_eq!(arrange(&[unknown], None)[1].routable(), None);
    }

    #[test]
    fn leavers_shrink_in_place_and_then_disappear() {
        let start = Instant::now();
        let mut rows = Rows::new();
        rows.reset(apps("a b c"), start, || ());
        rows.update(apps("a c"), true, start, || ());
        assert_eq!(order(&rows), "a b c");
        assert_eq!(rows.extent(start).0, 3.0);
        let later = start + REVEAL + Duration::from_millis(1);
        assert!(!rows.settle(later));
        assert_eq!(order(&rows), "a c");
    }

    #[test]
    fn newcomers_grow_in_at_their_position() {
        let start = Instant::now();
        let mut rows = Rows::new();
        rows.reset(apps("a c"), start, || ());
        rows.update(apps("a b c"), true, start, || ());
        assert_eq!(order(&rows), "a b c");
        assert_eq!(rows.extent(start).0, 2.0);
        assert_eq!(rows.extent(start + REVEAL).0, 3.0);
    }

    #[test]
    fn an_app_that_returns_mid_exit_grows_back_without_a_jump() {
        let start = Instant::now();
        let mut rows = Rows::new();
        rows.reset(apps("a"), start, || ());
        rows.update(Vec::new(), true, start, || ());
        let middle = start + REVEAL / 4;
        let before = rows.extent(middle).0;
        assert!(before > 0.0 && before < 1.0);
        rows.update(apps("a"), true, middle, || ());
        assert!((rows.extent(middle).0 - before).abs() < 1e-4);
        assert_eq!(rows.extent(middle + REVEAL).0, 1.0);
    }

    #[test]
    fn without_animation_changes_are_immediate() {
        let start = Instant::now();
        let mut rows = Rows::new();
        rows.reset(apps("a b"), start, || ());
        rows.update(apps("b c"), false, start, || ());
        assert_eq!(order(&rows), "b c");
        assert_eq!(rows.extent(start).0, 2.0);
    }
}
