// SPDX-License-Identifier: MPL-2.0
//! Rate-limited presentation-gap snapshots on the guest scheduler thread.
//! All observations are passive. A stalled host loop cannot sample itself.
use std::time::{Duration, Instant};

const TIMES_MS: [u64; 3] = [1500, 4000, 10000];

#[derive(Default)]
pub(crate) struct Monitor {
    enabled: Option<bool>,
    frame: u64,
    last: Option<Instant>,
    since: Option<Instant>,
    stage: usize,
}

impl Monitor {
    pub(crate) fn poll(&mut self, frame: u64, active: bool, game: &str) -> Option<(usize, u128)> {
        if frame == 0 && self.frame == 0 {
            return None;
        }
        if !*self.enabled.get_or_insert_with(|| {
            game == "com.ea.deadspace.bv"
                && std::env::var_os("TOUCHHLE_DS_FRAME_STEP").is_none()
                && std::env::var("TOUCHHLE_DS_STALL_TRACE").as_deref() != Ok("0")
        }) {
            return None;
        }
        self.sample(Instant::now(), frame, active)
    }

    fn sample(&mut self, now: Instant, frame: u64, foreground: bool) -> Option<(usize, u128)> {
        // A gap in polling may include suspension. Do not count that as a hang.
        let gap = self
            .last
            .replace(now)
            .is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(1));
        if !foreground || frame == 0 || frame != self.frame || gap {
            self.frame = frame;
            self.stage = 0;
            self.since = foreground.then_some(now);
            return None;
        }
        let age = now.saturating_duration_since(*self.since.get_or_insert(now));
        if age < Duration::from_millis(*TIMES_MS.get(self.stage)?) {
            return None;
        }
        self.stage += 1;
        Some((self.stage, age.as_millis()))
    }
}

fn callers(
    mut fp: u32,
    stack: &std::ops::RangeInclusive<u32>,
    mut read: impl FnMut(u32) -> Option<(u32, u32)>,
) -> Vec<u32> {
    let mut result = Vec::new();
    for _ in 0..12 {
        if fp % 4 != 0
            || !stack.contains(&fp)
            || !fp.checked_add(7).is_some_and(|last| stack.contains(&last))
        {
            break;
        }
        let Some((next, lr)) = read(fp) else { break };
        result.push(lr);
        if next <= fp {
            break;
        }
        fp = next;
    }
    result
}

impl super::Environment {
    pub(crate) fn report_game_stall(&self, stage: usize, age: u128, frame: u64) {
        use super::{abi, Cpu, ThreadBlock};
        let now = Instant::now();
        log!(
            "[DSstall] pid={} frame={} age_ms={} sample={} current={} threads={}",
            std::process::id(),
            frame,
            age,
            stage,
            self.current_thread,
            self.threads.len()
        );
        let owner =
            |id| (0..self.threads.len()).find(|&t| self.mutex_state.mutex_is_locked_by(id, t));
        for (tid, thread) in self
            .threads
            .iter()
            .enumerate()
            .filter(|(_, t)| t.active)
            .take(32)
        {
            let regs = if tid == self.current_thread {
                self.cpu.regs()
            } else if let Some(context) = &thread.guest_context {
                &context.regs
            } else {
                log!(
                    "[DSstall] tid={} missing context wait={:?}",
                    tid,
                    thread.blocked_by
                );
                continue;
            };
            let stack = thread.stack.as_ref().map(|bounds| {
                callers(regs[abi::FRAME_POINTER], bounds, |addr| {
                    let ptr = crate::mem::Ptr::from_bits(addr);
                    let b = self.mem.get_bytes_fallible(ptr, 8)?;
                    Some((
                        u32::from_le_bytes(b.get(..4)?.try_into().ok()?),
                        u32::from_le_bytes(b.get(4..8)?.try_into().ok()?),
                    ))
                })
            });
            log!(
                "[DSstall] tid={} pc={:#010x} lr={:#010x} wait={:?} callers={:x?}",
                tid,
                regs[Cpu::PC],
                regs[Cpu::LR],
                thread.blocked_by,
                stack
            );
            match &thread.blocked_by {
                ThreadBlock::Sleeping(until) => log!(
                    "[DSstall] tid={} sleep_left_us={}",
                    tid,
                    until.saturating_duration_since(now).as_micros()
                ),
                ThreadBlock::Mutex(id) => {
                    log!("[DSstall] tid={} mutex={} owner={:?}", tid, id, owner(*id))
                }
                ThreadBlock::Semaphore(sem) => {
                    if let Some(s) = self.libc_state.semaphore.open_semaphores.get(sem) {
                        if let Ok(s) = s.try_borrow() {
                            log!(
                                "[DSstall] tid={} sem={:?} count={} waiters={}",
                                tid,
                                sem,
                                s.value,
                                s.waiting.len()
                            );
                        }
                    }
                }
                ThreadBlock::Condition(cond, _) => {
                    if let Some(c) = self.libc_state.pthread.cond.condition_variables.get(cond) {
                        log!(
                            "[DSstall] tid={} cond={:?} mutex={:?} owner={:?} waiters={} waking={}",
                            tid,
                            cond,
                            c.curr_mutex,
                            c.curr_mutex.and_then(owner),
                            c.waiting.len(),
                            c.waking.len()
                        );
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_reports_and_rearm() {
        let start = Instant::now();
        let mut w = Monitor::default();
        let mut at = |ms, f| w.sample(start + Duration::from_millis(ms), f, true);
        let mut reports = Vec::new();
        for n in 0..=120 {
            if let Some(r) = at(n * 100, 9892) {
                reports.push(r);
            }
        }
        assert_eq!(reports, [(1, 1500), (2, 4000), (3, 10000)]);
        for n in 121..=136 {
            assert_eq!(at(n * 100, n), None);
        }
        assert_eq!(at(14600, 136), None);
        assert_eq!(at(15100, 136), Some((1, 1500)));
    }

    #[test]
    fn ignore_background_startup_and_pause_gaps() {
        let start = Instant::now();
        let mut w = Monitor::default();
        for i in 0..25 {
            let t = start + Duration::from_millis(i * 500);
            assert_eq!(
                w.sample(t, if i < 6 { 0 } else { 42 }, i < 8 || i > 22),
                None
            );
        }
        assert_eq!(w.sample(start + Duration::from_secs(100), 42, true), None);
    }

    #[test]
    fn bounded_unwind() {
        let s = 0x1000..=0x10ff;
        assert_eq!(callers(0x1000, &s, |x| Some((x + 8, x))).len(), 12);
        assert_eq!(callers(0x1000, &s, |x| Some((x, 2))), [2]);
        assert!(callers(0x10fc, &s, |_| panic!()).is_empty());
        assert!(callers(0xffff_fffc, &(0..=u32::MAX), |_| panic!()).is_empty());
        assert!(callers(0x1000, &s, |_| None).is_empty());
    }

    #[test]
    fn a_frozen_frame_never_counts_background_time() {
        let now = Instant::now();
        let mut w = Monitor::default();
        for i in 0..=50 {
            let report = w.sample(
                now + Duration::from_millis(100 * i),
                123,
                !(10..=35).contains(&i),
            );
            assert_eq!(report, None);
        }
        assert_eq!(
            w.sample(now + Duration::from_millis(5100), 123, true),
            Some((1, 1500))
        );
        assert_eq!(w.sample(now + Duration::from_millis(5200), 124, true), None);
        assert_eq!(w.sample(now + Duration::from_millis(7500), 124, true), None);
    }
}
