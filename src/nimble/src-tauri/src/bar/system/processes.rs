//! Attribute process CPU deltas to the closest regular app.

use std::cmp::Reverse;
use std::collections::HashMap;

use super::{BusyApp, MemoryApp};

pub(super) type Pid = i32;

pub(super) struct Process {
    pub parent: Pid,
    pub started: (u64, u64),
    pub cpu_time: u64,
    /// The memory footprint in bytes, as Activity Monitor shows it.
    pub memory_bytes: u64,
}

pub(super) struct ProcessSample {
    /// Mach absolute ticks, the same units as each process's CPU time.
    pub time: u64,
    pub processes: HashMap<Pid, Process>,
    pub apps: HashMap<Pid, String>,
}

/// How many apps each panel list ranks, as the studio draws it.
const TOP_APPS: usize = 10;

impl ProcessSample {
    pub(super) fn busiest(&self, before: &Self, cores: usize) -> Option<Vec<BusyApp>> {
        let capacity = u128::from(self.time.checked_sub(before.time)?) * cores as u128;
        if capacity == 0 {
            return None;
        }

        let mut app_times = HashMap::<Pid, u128>::new();
        for (&pid, process) in &self.processes {
            let delta = before
                .processes
                .get(&pid)
                .filter(|old| old.started == process.started)
                .and_then(|old| process.cpu_time.checked_sub(old.cpu_time));
            // Idle apps count too, at 0%, so the list fills to ten.
            if let Some(delta) = delta
                && let Some(app) = self.app_for(pid)
            {
                *app_times.entry(app).or_default() += u128::from(delta);
            }
        }
        let mut ranked: Vec<_> = app_times.into_iter().collect();
        ranked.sort_unstable_by_key(|&(pid, time)| (Reverse(time), pid));
        Some(
            ranked
                .into_iter()
                .take(TOP_APPS)
                .map(|(pid, time)| BusyApp {
                    pid,
                    name: self.apps[&pid].clone(),
                    cpu_tenths: ((1000 * time.min(capacity) + capacity / 2) / capacity) as u16,
                })
                .collect(),
        )
    }

    /// The regular apps using the most memory, counting their helpers.
    pub(super) fn largest(&self) -> Vec<MemoryApp> {
        let mut app_bytes = HashMap::<Pid, u64>::new();
        for (&pid, process) in &self.processes {
            if let Some(app) = self.app_for(pid) {
                let total = app_bytes.entry(app).or_default();
                *total = total.saturating_add(process.memory_bytes);
            }
        }
        let mut ranked: Vec<_> = app_bytes
            .into_iter()
            .filter(|&(_, bytes)| bytes > 0)
            .collect();
        ranked.sort_unstable_by_key(|&(pid, bytes)| (Reverse(bytes), pid));
        ranked
            .into_iter()
            .take(TOP_APPS)
            .map(|(pid, bytes)| MemoryApp {
                pid,
                name: self.apps[&pid].clone(),
                bytes,
            })
            .collect()
    }

    fn app_for(&self, mut pid: Pid) -> Option<Pid> {
        // Bound the walk even if the process table changed during capture.
        for _ in 0..=self.processes.len() {
            if self.apps.contains_key(&pid) {
                return Some(pid);
            }
            let process = self.processes.get(&pid)?;
            if process.parent <= 0 {
                return None;
            }
            pid = process.parent;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(parent: Pid, cpu_time: u64) -> Process {
        Process {
            parent,
            started: (1, 0),
            cpu_time,
            memory_bytes: 0,
        }
    }

    #[test]
    fn ranks_regular_apps_with_their_nearest_helpers_on_the_whole_mac_scale() {
        let apps = [(1, "Editor"), (4, "Browser"), (6, "Terminal"), (7, "Mail")];
        let mut after = ProcessSample {
            time: 1100,
            apps: apps.map(|(pid, name)| (pid, name.to_owned())).into(),
            processes: [
                (1, process(0, 300)),
                (2, process(1, 450)),
                (3, process(2, 450)),
                (4, process(1, 500)),
                (5, process(4, 600)),
                (6, process(0, 400)),
                (7, process(0, 200)),
                (8, process(99, 1000)),
                (9, process(10, 1000)),
                (10, process(9, 1000)),
                (11, process(7, 1000)),
                (12, process(7, 1000)),
            ]
            .into(),
        };
        let before = ProcessSample {
            time: 100,
            apps: HashMap::new(),
            processes: after
                .processes
                .iter()
                .map(|(&pid, process)| {
                    (
                        pid,
                        Process {
                            cpu_time: 100,
                            ..*process
                        },
                    )
                })
                .filter(|&(pid, _)| pid != 12)
                .collect(),
        };
        after.processes.get_mut(&11).unwrap().started = (2, 0);

        let result = after.busiest(&before, 10).unwrap();
        // The Browser is itself regular and gets its helper even though its
        // parent is Editor. Reused PIDs and processes without an app are ignored.
        assert_eq!(
            result
                .iter()
                .map(|app| (app.name.as_str(), app.cpu_tenths))
                .take(3)
                .collect::<Vec<_>>(),
            [("Editor", 90), ("Browser", 90), ("Terminal", 30)]
        );
        // Low users follow, up to the list's length.
        assert!(result.len() <= TOP_APPS);
        assert!(after.busiest(&before, 0).is_none());
    }

    #[test]
    fn guards_missing_intervals_and_ignores_decreasing_counters() {
        let before = ProcessSample {
            time: 10,
            processes: [(1, process(0, 200))].into(),
            apps: HashMap::new(),
        };
        let mut after = ProcessSample {
            time: 10,
            processes: [(1, process(0, 100))].into(),
            apps: [(1, "Editor".into())].into(),
        };
        assert_eq!(after.busiest(&before, 10), None);
        after.time = 20;
        assert_eq!(after.busiest(&before, 10), Some(Vec::new()));
    }

    #[test]
    fn ranks_apps_by_memory_with_their_helpers() {
        let memory = |parent, memory_bytes| Process {
            memory_bytes,
            ..process(parent, 0)
        };
        let sample = ProcessSample {
            time: 0,
            processes: [
                (1, memory(0, 300)),
                (2, memory(1, 400)),
                (3, memory(0, 500)),
                (4, memory(0, 900)),
                (5, memory(0, 100)),
                (6, memory(0, 0)),
            ]
            .into(),
            apps: [
                (1, "Browser".into()),
                (3, "Editor".into()),
                (5, "Mail".into()),
                (6, "Idle".into()),
            ]
            .into(),
        };
        assert_eq!(
            sample.largest(),
            [
                MemoryApp {
                    pid: 1,
                    name: "Browser".into(),
                    bytes: 700
                },
                MemoryApp {
                    pid: 3,
                    name: "Editor".into(),
                    bytes: 500
                },
                MemoryApp {
                    pid: 5,
                    name: "Mail".into(),
                    bytes: 100
                },
            ]
        );
    }
}
