//! Spots pages that never finish loading. Each navigation gets a generation number; when its timer
//! fires, the page counts as stuck only if that exact navigation is still pending.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

pub const LOAD_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Default)]
pub struct Watchdog(Arc<Mutex<(u64, HashMap<String, u64>)>>);

impl Watchdog {
    /// A navigation began. Returns its generation; a newer one replaces any older.
    pub fn start(&self, id: &str) -> u64 {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.0 += 1;
        let n = g.0;
        g.1.insert(id.to_string(), n);
        n
    }

    pub fn finish(&self, id: &str) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .remove(id);
    }

    /// True once, only if navigation `generation` of `id` is still pending.
    pub fn expire(&self, id: &str, generation: u64) -> bool {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.1.get(id) == Some(&generation) {
            g.1.remove(id);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_page_expires_once() {
        let w = Watchdog::default();
        let g = w.start("a");
        assert!(w.expire("a", g));
        assert!(!w.expire("a", g));
    }

    #[test]
    fn finished_or_replaced_navigations_do_not_expire() {
        let w = Watchdog::default();
        let g1 = w.start("a");
        w.finish("a");
        assert!(!w.expire("a", g1));
        let g2 = w.start("a");
        let g3 = w.start("a"); // user retried
        assert!(!w.expire("a", g2));
        assert!(w.expire("a", g3));
    }

    #[test]
    fn sessions_are_independent() {
        let w = Watchdog::default();
        let (ga, gb) = (w.start("a"), w.start("b"));
        w.finish("a");
        assert!(w.expire("b", gb) && !w.expire("a", ga));
    }
}
