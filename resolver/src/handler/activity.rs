//! Bounded, process-local aggregates. No client addresses or query names are retained.
use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use utoipa::ToSchema;

const SAMPLES: usize = 60;
const SECONDS: u64 = 10;

#[derive(Default, Clone, Copy, Serialize, ToSchema)]
pub struct Sample {
    queries: u64,
    intercepted: u64,
    failures: u64,
}

impl Sample {
    fn add(&mut self, intercepted: bool, failed: bool) {
        self.queries += 1;
        self.intercepted += u64::from(intercepted);
        self.failures += u64::from(failed);
    }
}

#[derive(Default)]
struct Counters {
    totals: Sample,
    latency: Duration,
    history: std::collections::VecDeque<Sample>,
    tick: u64,
}

impl Counters {
    fn advance(&mut self, tick: u64) {
        let elapsed = tick.saturating_sub(self.tick).min(SAMPLES as u64);
        self.tick = tick;
        for _ in 0..elapsed {
            self.history.pop_front();
            self.history.push_back(Sample::default());
        }
    }
}

pub struct Activity {
    started: Instant,
    counters: Mutex<Counters>,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            counters: Mutex::new(Counters {
                history: vec![Sample::default(); SAMPLES].into(),
                ..Default::default()
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct Traffic {
    totals: Sample,
    average_ms: Option<f64>,
    uptime_seconds: u64,
    bucket_seconds: u64,
    history: Vec<Sample>,
}

impl Activity {
    pub fn record(&self, latency: Duration, intercepted: bool, failed: bool) {
        let mut counters = self.counters.lock().unwrap();
        counters.advance(self.started.elapsed().as_secs() / SECONDS);
        counters.totals.add(intercepted, failed);
        counters.latency += latency;
        counters
            .history
            .back_mut()
            .unwrap()
            .add(intercepted, failed);
    }

    pub fn snapshot(&self) -> Traffic {
        let mut counters = self.counters.lock().unwrap();
        let uptime_seconds = self.started.elapsed().as_secs();
        counters.advance(uptime_seconds / SECONDS);
        Traffic {
            totals: counters.totals,
            average_ms: (counters.totals.queries > 0)
                .then(|| counters.latency.as_secs_f64() * 1000.0 / counters.totals.queries as f64),
            uptime_seconds,
            bucket_seconds: SECONDS,
            history: counters.history.iter().copied().collect(),
        }
    }
}

#[test]
fn idle_buckets_expire_without_losing_totals() {
    let activity = Activity::default();
    assert!(activity.snapshot().average_ms.is_none());
    activity.record(Duration::from_millis(4), true, false);
    activity.record(Duration::from_millis(6), false, true);
    let sample = activity.snapshot();
    assert_eq!(sample.totals.queries, 2);
    assert_eq!(sample.totals.intercepted, 1);
    assert_eq!(sample.totals.failures, 1);
    assert_eq!(sample.average_ms, Some(5.0));
    let mut counters = activity.counters.lock().unwrap();
    counters.advance(500);
    assert!(counters.history.iter().all(|s| s.queries == 0));
    assert_eq!(counters.totals.queries, 2);
}
