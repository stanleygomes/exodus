//! Tempo de pintura por quadro (`EXODUS_TRACE_FRAMES=1`): p50/p99 no log a
//! cada [`REPORT_EVERY`]. Base dos benchmarks do M4.

use std::time::{Duration, Instant};

/// Intervalo entre relatórios.
pub const REPORT_EVERY: Duration = Duration::from_secs(2);

/// Junta as amostras e relata de tempos em tempos.
#[derive(Debug)]
pub struct FrameStats {
    enabled: bool,
    samples: Vec<Duration>,
    since: Instant,
}

impl Default for FrameStats {
    fn default() -> Self {
        Self::new(std::env::var("EXODUS_TRACE_FRAMES").is_ok_and(|v| v == "1"))
    }
}

/// Resumo de um intervalo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Quadros.
    pub frames: usize,
    /// Mediana.
    pub p50: Duration,
    /// Percentil 99.
    pub p99: Duration,
    /// Pior.
    pub max: Duration,
}

impl FrameStats {
    /// Liga ou desliga a coleta.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            samples: Vec::with_capacity(1024),
            since: Instant::now(),
        }
    }

    /// `true` se está coletando.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Registra um quadro; relata no log quando passa o intervalo.
    pub fn record(&mut self, paint: Duration) {
        if !self.enabled {
            return;
        }
        self.samples.push(paint);
        if self.since.elapsed() >= REPORT_EVERY
            && let Some(s) = summarize(&mut self.samples)
        {
            tracing::info!(
                frames = s.frames,
                p50_us = s.p50.as_micros(),
                p99_us = s.p99.as_micros(),
                max_us = s.max.as_micros(),
                "frame paint"
            );
            self.samples.clear();
            self.since = Instant::now();
        }
    }
}

/// p50/p99/max das amostras (ordena no lugar).
pub fn summarize(samples: &mut [Duration]) -> Option<Summary> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let at = |q: usize| samples[(samples.len() - 1) * q / 100];
    Some(Summary {
        frames: samples.len(),
        p50: at(50),
        p99: at(99),
        max: at(100),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentis() {
        let mut v: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        let s = summarize(&mut v).unwrap();
        assert_eq!(s.frames, 100);
        assert_eq!(s.p50, Duration::from_millis(50));
        assert_eq!(s.p99, Duration::from_millis(99));
        assert_eq!(s.max, Duration::from_millis(100));
        assert!(summarize(&mut []).is_none());
    }
}
