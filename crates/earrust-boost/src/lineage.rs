//! Which processes must never be a source.
//!
//! A capture takes the sound of a process and of everything that process
//! started. If that includes this program, the capture hears what the booster
//! plays, which is played again, louder, and heard again: a howl at full
//! volume. So this process and the processes it descends from are refused.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Longer than any real chain of parents; only there to end a walk through a
/// table that is wrong.
const MAX_DEPTH: usize = 64;

/// The ids of this process and of the running processes it descends from.
///
/// Read once: a process keeps its parents for as long as it lives.
pub(crate) fn own() -> Vec<u32> {
    // Without the table only this process itself is known, which still is the
    // most direct way into the loop.
    ancestors(std::process::id(), &parents().unwrap_or_default(), created)
}

/// The running processes and which of them started which, as they were when
/// the table was read.
///
/// A capture takes a process together with everything it started. Whoever
/// names several processes to a booster needs this to find out whether one of
/// them is already part of another, and would be played twice.
pub struct ProcessTable {
    /// Pairs of a process and its parent.
    parents: Vec<(u32, u32)>,
}

impl ProcessTable {
    /// Reads the table. It plays nothing and changes nothing.
    pub fn read() -> crate::Result<Self> {
        Ok(Self {
            parents: parents()?,
        })
    }

    /// `pid` and the running processes it descends from, the nearest first.
    /// A process that is not in the table is alone in the answer.
    pub fn ancestors(&self, pid: u32) -> Vec<u32> {
        ancestors(pid, &self.parents, created)
    }
}

/// Walks from `pid` up through `parents`, pairs of a process and its parent.
///
/// Windows keeps the id of the parent in a process after the parent has
/// ended, and gives that id to a new process sooner or later. A parent is
/// therefore only believed if it is older than its child: `created` returns
/// when a process was started, or `None` if that cannot be found out.
fn ancestors(pid: u32, parents: &[(u32, u32)], created: impl Fn(u32) -> Option<u64>) -> Vec<u32> {
    let mut line = vec![pid];
    let mut child = pid;
    while line.len() < MAX_DEPTH {
        let Some(&(_, parent)) = parents.iter().find(|(process, _)| *process == child) else {
            break;
        };
        let running = parents.iter().any(|(process, _)| *process == parent);
        if parent == 0 || !running || line.contains(&parent) {
            break;
        }
        // A process whose age stays unknown is one that Windows protects, and
        // nothing a user turns up. Its parent is believed. For this program
        // that refuses one process too many rather than risking the howl; for
        // a table it can count a process to a family that does not carry it.
        // Such a process is turned down with the family and played by nobody,
        // so it is silent while the family is boosted. The other mistake
        // would leave a process out that a capture does carry, at a level
        // the booster does not divide by.
        if let (Some(parent_start), Some(child_start)) = (created(parent), created(child))
            && parent_start > child_start
        {
            break;
        }
        line.push(parent);
        child = parent;
    }
    line
}

/// Every running process with the id of its parent.
fn parents() -> windows::core::Result<Vec<(u32, u32)>> {
    let mut all = Vec::new();
    // SAFETY: the snapshot handle is new and owned by nobody else; the entry
    // announces its own size, as the calls require, and outlives them.
    unsafe {
        let snapshot =
            OwnedHandle::from_raw_handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?.0);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(HANDLE(snapshot.as_raw_handle()), &mut entry);
        while more.is_ok() {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(HANDLE(snapshot.as_raw_handle()), &mut entry);
        }
    }
    Ok(all)
}

/// When the process with the id `pid` was started, in the 100 ns steps of a
/// `FILETIME`: with the id, what tells a process from every other.
///
/// The id alone does not. Windows gives it to a new process once its owner
/// has ended, so whoever notes something about a process, to act on it
/// later, has to note this with it. `None` if no process has the id any
/// more, and for a process that Windows tells nothing about. It only asks
/// Windows, and changes nothing.
pub fn process_started(pid: u32) -> Option<u64> {
    created(pid)
}

/// When a process was started, in the 100 ns steps of a `FILETIME`.
fn created(pid: u32) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [start, exit, kernel, user] = &mut times;
    // SAFETY: the process handle is new and owned by nobody else, and the four
    // times are valid for writes.
    unsafe {
        let process = OwnedHandle::from_raw_handle(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                .ok()?
                .0,
        );
        GetProcessTimes(HANDLE(process.as_raw_handle()), start, exit, kernel, user).ok()?;
    }
    Some(u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ages by process id: a larger number is a later start.
    fn ages(table: &[(u32, u64)]) -> impl Fn(u32) -> Option<u64> + '_ {
        |pid| {
            table
                .iter()
                .find(|(process, _)| *process == pid)
                .map(|(_, start)| *start)
        }
    }

    #[test]
    fn follows_the_parents_up_to_the_first() {
        let parents = [(10, 0), (20, 10), (30, 20), (40, 30), (50, 20)];
        let ages = ages(&[(10, 1), (20, 2), (30, 3), (40, 4), (50, 5)]);
        assert_eq!(ancestors(40, &parents, &ages), [40, 30, 20, 10]);
        // A process beside the line, or below it, is not in it.
        assert_eq!(ancestors(30, &parents, &ages), [30, 20, 10]);
        assert_eq!(ancestors(10, &parents, &ages), [10]);
    }

    #[test]
    fn stops_at_a_parent_that_has_ended() {
        let parents = [(30, 20), (40, 30)];
        assert_eq!(ancestors(40, &parents, ages(&[(30, 3), (40, 4)])), [40, 30]);
        // Not even this process is in the table: it is still refused itself.
        assert_eq!(ancestors(99, &parents, ages(&[])), [99]);
        assert_eq!(ancestors(99, &[], ages(&[])), [99]);
    }

    #[test]
    fn does_not_take_a_younger_process_with_the_id_of_the_parent() {
        // 20 ended and its id went to a browser, which 10 has nothing to do with.
        let parents = [(10, 0), (20, 10), (30, 20)];
        assert_eq!(
            ancestors(30, &parents, ages(&[(10, 1), (20, 9), (30, 3)])),
            [30]
        );
        // Started at the same moment counts as the parent: better one refused
        // too many than one too few.
        assert_eq!(
            ancestors(30, &parents, ages(&[(10, 1), (20, 3), (30, 3)])),
            [30, 20, 10]
        );
    }

    #[test]
    fn keeps_a_parent_whose_age_is_unknown() {
        let parents = [(10, 0), (20, 10), (30, 20)];
        assert_eq!(
            ancestors(30, &parents, ages(&[(10, 1), (30, 3)])),
            [30, 20, 10]
        );
        assert_eq!(ancestors(30, &parents, ages(&[])), [30, 20, 10]);
    }

    #[test]
    fn ends_in_a_table_that_runs_in_circles() {
        let parents = [(10, 30), (20, 10), (30, 20), (40, 40)];
        assert_eq!(ancestors(30, &parents, ages(&[])), [30, 20, 10]);
        assert_eq!(ancestors(40, &parents, ages(&[])), [40]);

        let endless: Vec<(u32, u32)> = (1..1000).map(|pid| (pid, pid + 1)).collect();
        assert_eq!(ancestors(1, &endless, ages(&[])).len(), MAX_DEPTH);
    }

    /// Reads the real process table, which plays nothing and changes nothing.
    #[test]
    fn finds_this_process_and_what_started_it() {
        let own_pid = std::process::id();
        let table = parents().unwrap();
        assert!(table.iter().any(|(process, _)| *process == own_pid));
        assert!(created(own_pid).is_some());
        assert_eq!(process_started(own_pid), created(own_pid));

        let line = own();
        // What an owner reads is the same walk through the same table.
        assert_eq!(ProcessTable::read().unwrap().ancestors(own_pid), line);
        assert_eq!(line[0], own_pid);
        assert!(!line.contains(&0));
        // The test was started by something that waits for it to end.
        assert!(line.len() >= 2, "{line:?}");
        for (at, pid) in line.iter().enumerate() {
            assert!(!line[..at].contains(pid));
        }
    }
}
