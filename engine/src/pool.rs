use parking_lot::{Condvar, Mutex};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Paused,
    Cancelled,
}

pub struct Control {
    state: Mutex<RunState>,
    cv: Condvar,
    active: AtomicUsize,
    max: usize,
}

impl Control {
    pub fn new(max: usize) -> Control {
        let max = max.max(1);
        Control { state: Mutex::new(RunState::Running), cv: Condvar::new(), active: AtomicUsize::new(max), max }
    }

    pub fn max(&self) -> usize {
        self.max
    }

    pub fn state(&self) -> RunState {
        *self.state.lock()
    }

    pub fn set(&self, s: RunState) {
        let mut g = self.state.lock();
        if *g == RunState::Cancelled {
            return;
        }
        *g = s;
        self.cv.notify_all();
    }

    pub fn set_threads(&self, n: usize) {
        self.active.store(n.clamp(1, self.max), Ordering::SeqCst);
        let _g = self.state.lock();
        self.cv.notify_all();
    }

    pub fn threads(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    pub fn cancelled(&self) -> bool {
        *self.state.lock() == RunState::Cancelled
    }

    pub fn checkpoint(&self, worker: usize) -> bool {
        let mut g = self.state.lock();
        loop {
            match *g {
                RunState::Cancelled => return false,
                RunState::Running if worker < self.active.load(Ordering::SeqCst) => return true,
                _ => {
                    self.cv.wait_for(&mut g, Duration::from_millis(500));
                }
            }
        }
    }
}

pub fn run_items<T: Send, F: Fn(usize, T) + Sync>(ctl: &Control, items: Vec<T>, f: F) -> bool {
    if items.is_empty() {
        return !ctl.cancelled();
    }
    let workers = ctl.max().min(items.len());
    let queue = Mutex::new(items.into_iter().collect::<VecDeque<T>>());
    std::thread::scope(|s| {
        for w in 0..workers {
            let q = &queue;
            let f = &f;
            s.spawn(move || {
                crate::prio::lower_current_thread();
                loop {
                    if !ctl.checkpoint(w) {
                        return;
                    }
                    let item = q.lock().pop_front();
                    match item {
                        Some(it) => f(w, it),
                        None => return,
                    }
                }
            });
        }
    });
    !ctl.cancelled()
}
