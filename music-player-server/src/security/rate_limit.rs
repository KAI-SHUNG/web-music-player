use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct IpFailureState {
    failures: VecDeque<Instant>,
    locked_until: Option<Instant>,
    lockout_level: u32,
}

#[derive(Debug)]
pub struct LoginRateLimiter {
    max_failures: usize,
    window: Duration,
    ips: Mutex<HashMap<String, IpFailureState>>,
}

impl LoginRateLimiter {
    pub fn new(max_failures: usize, window_secs: u64) -> Self {
        Self {
            max_failures: max_failures.max(1),
            window: Duration::from_secs(window_secs.max(10)),
            ips: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `Some(retry_after_secs)` if currently locked out.
    pub fn check_locked(&self, ip: &str) -> Option<u64> {
        let now = Instant::now();
        let mut map = self.ips.lock().expect("rate limiter lock");
        if let Some(state) = map.get_mut(ip) {
            if let Some(until) = state.locked_until {
                if until > now {
                    return Some(until.duration_since(now).as_secs().max(1));
                }
                state.locked_until = None;
            }
        }
        None
    }

    pub fn record_failure(&self, ip: &str) {
        let now = Instant::now();
        let mut map = self.ips.lock().expect("rate limiter lock");
        if map.len() > 4096 && !map.contains_key(ip) {
            map.retain(|_, s| {
                s.locked_until.map(|u| u > now).unwrap_or(false)
                    || s.failures
                        .back()
                        .map(|t| now.duration_since(*t) <= self.window)
                        .unwrap_or(false)
            });
        }
        let state = map.entry(ip.to_string()).or_insert_with(|| IpFailureState {
            failures: VecDeque::new(),
            locked_until: None,
            lockout_level: 0,
        });
        while let Some(&front) = state.failures.front() {
            if now.duration_since(front) > self.window {
                state.failures.pop_front();
            } else {
                break;
            }
        }
        state.failures.push_back(now);
        if state.failures.len() >= self.max_failures {
            let minutes = (5u64.saturating_mul(1u64 << state.lockout_level.min(4))).min(60);
            state.lockout_level = state.lockout_level.saturating_add(1);
            state.locked_until = Some(now + Duration::from_secs(minutes * 60));
            state.failures.clear();
        }
    }

    pub fn record_success(&self, ip: &str) {
        let mut map = self.ips.lock().expect("rate limiter lock");
        map.remove(ip);
    }
}
