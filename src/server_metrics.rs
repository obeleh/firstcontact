//! Tick work time and game traffic for the dedicated server's metrics file
//! (#159). Load tests read these to judge whether a full server keeps up.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Upper bounds of the tick-time histogram buckets, in seconds.
pub const BUCKETS: [f64; 13] = [
    0.00025, 0.0005, 0.001, 0.002, 0.004, 0.006, 0.008, 0.010, 0.012, 0.016, 0.025, 0.050, 0.100,
];

/// How long each simulation tick spent working, not sleeping.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct TickTimes {
    /// Ticks at or under each bound in `BUCKETS` (not cumulative).
    buckets: [u64; BUCKETS.len()],
    count: u64,
    sum_us: u64,
    /// Longest tick since the last `render`.
    window_max_us: u64,
    /// Ticks that the schedule skipped because the loop fell behind.
    missed: u64,
}

impl TickTimes {
    pub fn record(&mut self, work: Duration) {
        let secs = work.as_secs_f64();
        if let Some(i) = BUCKETS.iter().position(|&b| secs <= b) {
            self.buckets[i] += 1;
        }
        let us = work.as_micros() as u64;
        self.count += 1;
        self.sum_us += us;
        self.window_max_us = self.window_max_us.max(us);
    }

    pub fn skipped(&mut self, ticks: u8) {
        self.missed += u64::from(ticks);
    }

    /// Prometheus text for the histogram, the window maximum and the
    /// skipped ticks. Starts a new window for the maximum.
    pub fn render(&mut self) -> String {
        let mut out = String::from(
            "# HELP firstcontact_server_tick_seconds Time each simulation tick spent working\n\
             # TYPE firstcontact_server_tick_seconds histogram\n",
        );
        let mut cumulative = 0;
        for (bound, n) in BUCKETS.iter().zip(self.buckets) {
            cumulative += n;
            out += &format!(
                "firstcontact_server_tick_seconds_bucket{{le=\"{bound}\"}} {cumulative}\n"
            );
        }
        out += &format!(
            "firstcontact_server_tick_seconds_bucket{{le=\"+Inf\"}} {count}\n\
             firstcontact_server_tick_seconds_sum {sum}\n\
             firstcontact_server_tick_seconds_count {count}\n\
             # HELP firstcontact_server_tick_max_seconds Longest tick in the last 5s window\n\
             # TYPE firstcontact_server_tick_max_seconds gauge\n\
             firstcontact_server_tick_max_seconds {max}\n\
             # HELP firstcontact_server_missed_ticks_total Ticks skipped because the loop fell behind\n\
             # TYPE firstcontact_server_missed_ticks_total counter\n\
             firstcontact_server_missed_ticks_total {missed}\n",
            count = self.count,
            sum = self.sum_us as f64 / 1e6,
            max = self.window_max_us as f64 / 1e6,
            missed = self.missed,
        );
        self.window_max_us = 0;
        out + &traffic()
    }
}

static TCP_SENT: AtomicU64 = AtomicU64::new(0);
static UDP_SENT: AtomicU64 = AtomicU64::new(0);
static TCP_RECEIVED: AtomicU64 = AtomicU64::new(0);
static UDP_RECEIVED: AtomicU64 = AtomicU64::new(0);

/// Count game bytes this process put on, or took off, the network.
pub fn sent(udp: bool, bytes: usize) {
    let counter = if udp { &UDP_SENT } else { &TCP_SENT };
    counter.fetch_add(bytes as u64, Ordering::Relaxed);
}

pub fn received(udp: bool, bytes: usize) {
    let counter = if udp { &UDP_RECEIVED } else { &TCP_RECEIVED };
    counter.fetch_add(bytes as u64, Ordering::Relaxed);
}

fn traffic() -> String {
    let load = |c: &AtomicU64| c.load(Ordering::Relaxed);
    format!(
        "# HELP firstcontact_server_sent_bytes_total Game payload bytes sent, by transport\n\
         # TYPE firstcontact_server_sent_bytes_total counter\n\
         firstcontact_server_sent_bytes_total{{transport=\"tcp\"}} {}\n\
         firstcontact_server_sent_bytes_total{{transport=\"udp\"}} {}\n\
         # HELP firstcontact_server_received_bytes_total Game payload bytes received, by transport\n\
         # TYPE firstcontact_server_received_bytes_total counter\n\
         firstcontact_server_received_bytes_total{{transport=\"tcp\"}} {}\n\
         firstcontact_server_received_bytes_total{{transport=\"udp\"}} {}\n",
        load(&TCP_SENT),
        load(&UDP_SENT),
        load(&TCP_RECEIVED),
        load(&UDP_RECEIVED),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_times_render_a_cumulative_histogram_and_reset_the_window_max() {
        let mut t = TickTimes::default();
        for us in [100, 300, 900, 9_000, 11_000, 200_000] {
            t.record(Duration::from_micros(us));
        }
        t.skipped(3);
        let text = t.render();
        for line in [
            "firstcontact_server_tick_seconds_bucket{le=\"0.00025\"} 1\n",
            "firstcontact_server_tick_seconds_bucket{le=\"0.001\"} 3\n",
            "firstcontact_server_tick_seconds_bucket{le=\"0.01\"} 4\n",
            "firstcontact_server_tick_seconds_bucket{le=\"0.012\"} 5\n",
            "firstcontact_server_tick_seconds_bucket{le=\"0.1\"} 5\n",
            "firstcontact_server_tick_seconds_bucket{le=\"+Inf\"} 6\n",
            "firstcontact_server_tick_seconds_count 6\n",
            "firstcontact_server_tick_seconds_sum 0.2213\n",
            "firstcontact_server_tick_max_seconds 0.2\n",
            "firstcontact_server_missed_ticks_total 3\n",
        ] {
            assert!(text.contains(line), "missing {line:?} in\n{text}");
        }
        assert!(
            t.render()
                .contains("firstcontact_server_tick_max_seconds 0\n")
        );
        assert!(text.contains("firstcontact_server_sent_bytes_total{transport=\"udp\"} "));
    }
}
