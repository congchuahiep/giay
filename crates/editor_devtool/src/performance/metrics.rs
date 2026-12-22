//! Rolling interaction and frame metrics for the Performance tab.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Maximum interaction samples kept in the rolling history.
pub(crate) const INTERACTION_CAPACITY: usize = 100;

/// Maximum frame samples kept in the rolling history.
pub(crate) const FRAME_CAPACITY: usize = 200;

/// One frame's measured work, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FrameBreakdown {
    pub(crate) events_ms: f64,
    pub(crate) tasks_ms: f64,
    pub(crate) tree_ms: f64,
    pub(crate) layout_ms: f64,
    pub(crate) render_ms: f64,
    pub(crate) present_ms: f64,
    pub(crate) total_ms: f64,
}

/// Interaction latency summary over the rolling history.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InpSummary {
    pub(crate) latest_ms: f64,
    pub(crate) p50_ms: f64,
    pub(crate) p95_ms: f64,
    pub(crate) p99_ms: f64,
    pub(crate) max_ms: f64,
    pub(crate) count: usize,
}

/// The performance values shown by one Performance tab update.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PerformanceSnapshot {
    pub(crate) inp: Option<InpSummary>,
    pub(crate) frame_latest_ms: Option<f64>,
    pub(crate) frame_p95_ms: Option<f64>,
    pub(crate) breakdown: Option<FrameBreakdown>,
    pub(crate) frame_count: usize,
    pub(crate) sparkline_ms: Vec<f32>,
}

/// Stage timestamps accumulated for the frame currently being drawn.
#[derive(Default)]
pub(crate) struct FrameAccumulator {
    events_started: Option<Instant>,
    events_ms: f64,
    tasks_started: Option<Instant>,
    tasks_ms: f64,
    tree_started: Option<Instant>,
    tree_ms: f64,
    layout_started: Option<Instant>,
    layout_ms: f64,
    render_started: Option<Instant>,
    render_ms: f64,
    present_started: Option<Instant>,
    before_render_at: Option<Instant>,
}

impl FrameAccumulator {
    pub(crate) fn before_presenting(&mut self, at: Instant) {
        self.present_started.get_or_insert(at);
    }

    pub(crate) fn before_render(&mut self, at: Instant) {
        self.before_render_at.get_or_insert(at);
        self.render_started.get_or_insert(at);
    }

    pub(crate) fn begin_events(&mut self, at: Instant) {
        self.events_started.get_or_insert(at);
    }

    pub(crate) fn begin_layout(&mut self, at: Instant) {
        self.layout_started.get_or_insert(at);
    }

    pub(crate) fn begin_tasks(&mut self, at: Instant) {
        self.tasks_started.get_or_insert(at);
    }

    pub(crate) fn begin_tree(&mut self, at: Instant) {
        self.tree_started.get_or_insert(at);
    }

    pub(crate) fn finish_events(&mut self, at: Instant) {
        finish_stage(&mut self.events_started, &mut self.events_ms, at);
    }

    pub(crate) fn finish_frame(&mut self, at: Instant) -> Option<(Instant, FrameBreakdown)> {
        let before_render = self.before_render_at.take()?;
        let present_ms = self
            .present_started
            .take()
            .map_or(0.0, |started| millis(at.saturating_duration_since(started)));
        let total_ms = self.events_ms
            + self.tasks_ms
            + self.tree_ms
            + self.layout_ms
            + self.render_ms
            + present_ms;
        let breakdown = FrameBreakdown {
            events_ms: self.events_ms,
            tasks_ms: self.tasks_ms,
            tree_ms: self.tree_ms,
            layout_ms: self.layout_ms,
            render_ms: self.render_ms,
            present_ms,
            total_ms,
        };
        *self = Self::default();
        Some((before_render, breakdown))
    }

    pub(crate) fn finish_layout(&mut self, at: Instant) {
        finish_stage(&mut self.layout_started, &mut self.layout_ms, at);
    }

    pub(crate) fn finish_render(&mut self, at: Instant) {
        finish_stage(&mut self.render_started, &mut self.render_ms, at);
    }

    pub(crate) fn finish_tasks(&mut self, at: Instant) {
        finish_stage(&mut self.tasks_started, &mut self.tasks_ms, at);
    }

    pub(crate) fn finish_tree(&mut self, at: Instant) {
        finish_stage(&mut self.tree_started, &mut self.tree_ms, at);
    }
}

fn finish_stage(started: &mut Option<Instant>, total: &mut f64, at: Instant) {
    if let Some(started) = started.take() {
        *total += millis(at.saturating_duration_since(started));
    }
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Interaction latencies and frame samples collected while recording.
#[derive(Default)]
pub(crate) struct TypingMetrics {
    interactions: VecDeque<Duration>,
    frames: VecDeque<FrameBreakdown>,
    pending: VecDeque<Instant>,
    current_frame: FrameAccumulator,
}

impl TypingMetrics {
    pub(crate) fn after_presenting(&mut self, at: Instant) {
        let Some((before_render, breakdown)) = self.current_frame.finish_frame(at) else {
            return;
        };

        self.record_frame(breakdown);
        self.complete_interactions(before_render, at);
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn frame(&mut self) -> &mut FrameAccumulator {
        &mut self.current_frame
    }

    pub(crate) fn record_interaction(&mut self, at: Instant) {
        if self.pending.len() >= INTERACTION_CAPACITY {
            self.pending.pop_front();
        }
        self.pending.push_back(at);
    }

    pub(crate) fn snapshot(&self) -> PerformanceSnapshot {
        let inp = self.inp_summary();
        let sparkline_ms = self.sparkline();
        let frame_latest_ms = self.frames.back().map(|breakdown| breakdown.total_ms);
        let frame_p95_ms = if self.frames.is_empty() {
            None
        } else {
            let mut totals: Vec<f64> =
                self.frames.iter().map(|breakdown| breakdown.total_ms).collect();
            totals.sort_by(f64::total_cmp);
            percentile(&totals, 95.0)
        };
        let breakdown = self.frames.back().copied();

        PerformanceSnapshot {
            inp,
            frame_latest_ms,
            frame_p95_ms,
            breakdown,
            frame_count: self.frames.len(),
            sparkline_ms,
        }
    }
}

impl TypingMetrics {
    fn complete_interactions(&mut self, before_render: Instant, presented_at: Instant) {
        while let Some(input_at) = self.pending.front().copied() {
            if input_at > before_render {
                break;
            }
            self.pending.pop_front();
            let latency = presented_at.saturating_duration_since(input_at);
            if self.interactions.len() >= INTERACTION_CAPACITY {
                self.interactions.pop_front();
            }
            self.interactions.push_back(latency);
        }
    }

    fn inp_summary(&self) -> Option<InpSummary> {
        let latest = self.interactions.back().copied()?;
        let mut values: Vec<f64> = self.interactions.iter().copied().map(millis).collect();
        values.sort_by(f64::total_cmp);
        let max_ms = values.last().copied().unwrap_or_else(|| millis(latest));
        Some(InpSummary {
            latest_ms: millis(latest),
            p50_ms: percentile(&values, 50.0)?,
            p95_ms: percentile(&values, 95.0)?,
            p99_ms: percentile(&values, 99.0)?,
            max_ms,
            count: self.interactions.len(),
        })
    }

    fn record_frame(&mut self, breakdown: FrameBreakdown) {
        if self.frames.len() >= FRAME_CAPACITY {
            self.frames.pop_front();
        }
        self.frames.push_back(breakdown);
    }

    fn sparkline(&self) -> Vec<f32> {
        self.interactions.iter().map(|duration| millis(*duration) as f32).collect()
    }
}

fn percentile(sorted: &[f64], percentile: f64) -> Option<f64> {
    let len = sorted.len();
    let last = len.checked_sub(1)?;
    let rank = ((percentile / 100.0) * len as f64).ceil() as usize;
    sorted.get(rank.saturating_sub(1).min(last)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    fn record_frame(metrics: &mut TypingMetrics, base: Instant) {
        metrics.frame().before_render(at(base, 0));
        metrics.after_presenting(at(base, 0));
    }

    #[test]
    fn interaction_latency_runs_until_next_present() {
        let base = Instant::now();
        let mut metrics = TypingMetrics::default();
        metrics.record_interaction(at(base, 0));
        metrics.frame().before_render(at(base, 2));
        metrics.after_presenting(at(base, 8));

        let inp = metrics.snapshot().inp.expect("one interaction");
        assert_eq!(inp.count, 1);
        assert_eq!(inp.latest_ms, 8.0);
        assert_eq!(inp.p99_ms, 8.0);
        assert_eq!(inp.max_ms, 8.0);
    }

    #[test]
    fn interactions_arriving_during_render_wait_for_the_next_frame() {
        let base = Instant::now();
        let mut metrics = TypingMetrics::default();
        metrics.record_interaction(at(base, 0));
        metrics.frame().before_render(at(base, 2));
        metrics.record_interaction(at(base, 4));
        metrics.after_presenting(at(base, 8));

        let first = metrics.snapshot();
        assert_eq!(first.inp.expect("first interaction").count, 1);

        metrics.frame().before_render(at(base, 12));
        metrics.after_presenting(at(base, 16));
        let second = metrics.snapshot();
        let inp = second.inp.expect("two interactions");
        assert_eq!(inp.count, 2);
        assert_eq!(inp.latest_ms, 12.0);
        assert_eq!(inp.p50_ms, 8.0);
    }

    #[test]
    fn interaction_history_is_capped_and_computes_percentiles() {
        let base = Instant::now();
        let mut metrics = TypingMetrics::default();
        for index in 1..=250_u64 {
            metrics.record_interaction(at(base, index));
        }
        metrics.frame().before_render(at(base, 300));
        metrics.after_presenting(at(base, 300));

        let snapshot = metrics.snapshot();
        let inp = snapshot.inp.expect("history");
        assert_eq!(inp.count, INTERACTION_CAPACITY);
        assert_eq!(inp.max_ms, 149.0);
        assert_eq!(inp.latest_ms, 50.0);
        assert!(inp.p99_ms >= inp.p95_ms);
        assert!(inp.p95_ms >= inp.p50_ms);
        assert_eq!(snapshot.sparkline_ms.len(), INTERACTION_CAPACITY);
    }

    #[test]
    fn frame_breakdown_reports_latest_and_p95() {
        let base = Instant::now();
        let mut metrics = TypingMetrics::default();
        metrics.record_interaction(at(base, 0));
        {
            let frame = metrics.frame();
            frame.begin_events(at(base, 1));
            frame.finish_events(at(base, 3));
            frame.begin_tasks(at(base, 3));
            frame.finish_tasks(at(base, 4));
            frame.begin_tree(at(base, 4));
            frame.finish_tree(at(base, 5));
            frame.begin_layout(at(base, 5));
            frame.finish_layout(at(base, 7));
            frame.before_render(at(base, 7));
            frame.finish_render(at(base, 11));
            frame.before_presenting(at(base, 11));
        }
        metrics.after_presenting(at(base, 16));

        let snapshot = metrics.snapshot();
        let breakdown = snapshot.breakdown.expect("one frame");
        assert_eq!(breakdown.events_ms, 2.0);
        assert_eq!(breakdown.tasks_ms, 1.0);
        assert_eq!(breakdown.tree_ms, 1.0);
        assert_eq!(breakdown.layout_ms, 2.0);
        assert_eq!(breakdown.render_ms, 4.0);
        assert_eq!(breakdown.present_ms, 5.0);
        assert_eq!(breakdown.total_ms, 15.0);
        assert_eq!(snapshot.frame_latest_ms, Some(15.0));
        assert_eq!(snapshot.frame_p95_ms, Some(15.0));
    }

    #[test]
    fn frame_history_is_capped_at_200() {
        let base = Instant::now();
        let mut metrics = TypingMetrics::default();
        for _ in 0..250 {
            record_frame(&mut metrics, base);
        }
        assert_eq!(metrics.snapshot().frame_count, FRAME_CAPACITY);
    }

    #[test]
    fn percentile_returns_none_for_an_empty_slice() {
        assert_eq!(percentile(&[], 50.0), None);
        assert_eq!(percentile(&[1.0, 2.0, 3.0], 50.0), Some(2.0));
    }
}
