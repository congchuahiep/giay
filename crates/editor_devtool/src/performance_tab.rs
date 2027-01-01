//! The performance tab of the devtool window.

use std::time::Duration;

use freya::prelude::*;
use theme::{ThemeColor, use_theme};

use crate::{
    performance::{FRAME_CAPACITY, INTERACTION_CAPACITY, PerformanceProbe, PerformanceSnapshot},
    ui::Card,
};

/// How often the tab polls a new performance snapshot.
const REFRESH_INTERVAL: Duration = Duration::from_millis(100);

/// Height of the INP sparkline, in pixels.
const SPARKLINE_HEIGHT: f32 = 28.0;

/// Upper bound of a good INP, one 60Hz frame.
const INP_GOOD_MS: f64 = 16.7;

/// Upper bound of an acceptable INP before it is poor.
const INP_FAIR_MS: f64 = 50.0;

/// How an INP value reads against the typing thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InpRating {
    Good,
    Fair,
    Poor,
}

fn inp_rating(ms: f64) -> InpRating {
    if ms <= INP_GOOD_MS {
        InpRating::Good
    } else if ms <= INP_FAIR_MS {
        InpRating::Fair
    } else {
        InpRating::Poor
    }
}

/// The typing INP card.
#[derive(PartialEq)]
struct InpCard {
    snapshot: State<PerformanceSnapshot>,
}

impl InpCard {
    fn new(snapshot: State<PerformanceSnapshot>) -> Self {
        Self { snapshot }
    }
}

impl Component for InpCard {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let (muted, primary, success, warning, error) = {
            let theme = theme.read();
            (
                theme.color(ThemeColor::TextSecondary),
                theme.color(ThemeColor::Accent),
                theme.color(ThemeColor::TextSuccess),
                theme.color(ThemeColor::TextWarning),
                theme.color(ThemeColor::TextDanger),
            )
        };
        let inp_color = |ms: f64| match inp_rating(ms) {
            InpRating::Good => success,
            InpRating::Fair => warning,
            InpRating::Poor => error,
        };
        let percentile = |label_text: &'static str, value_ms: Option<f64>| {
            let (value, color) = match value_ms {
                Some(ms) => (format!("{ms:.1} ms"), inp_color(ms)),
                None => ("-".to_string(), muted),
            };
            rect()
                .width(Size::flex(1.))
                .vertical()
                .spacing(2.)
                .child(label().color(muted).text(label_text))
                .child(
                    label().font_size(18.).font_weight(FontWeight::BOLD).color(color).text(value),
                )
                .into_element()
        };

        let snapshot = self.snapshot.read();
        let inp = snapshot.inp.as_ref();
        let (latest, latest_color, max, max_color, count) = match inp {
            Some(inp) => (
                format!("latest {:.1} ms", inp.latest_ms),
                inp_color(inp.latest_ms),
                format!("max {:.1} ms", inp.max_ms),
                inp_color(inp.max_ms),
                format!("{} / {INTERACTION_CAPACITY} samples", inp.count),
            ),
            None => (
                "latest -".to_string(),
                muted,
                "max -".to_string(),
                muted,
                format!("0 / {INTERACTION_CAPACITY} samples"),
            ),
        };
        let samples = &snapshot.sparkline_ms;
        let sparkline = if samples.is_empty() {
            rect()
                .width(Size::fill())
                .height(Size::px(SPARKLINE_HEIGHT))
                .center()
                .child(label().color(muted).text("No interactions yet"))
                .into_element()
        } else {
            let max = samples.iter().copied().fold(0.0_f32, f32::max).max(0.001);
            rect()
                .width(Size::fill())
                .height(Size::px(SPARKLINE_HEIGHT))
                .horizontal()
                .content(Content::Flex)
                .cross_align(Alignment::End)
                .children(samples.iter().map(|&ms| {
                    let height = ((ms / max) * SPARKLINE_HEIGHT).clamp(2.0, SPARKLINE_HEIGHT);
                    rect().width(Size::flex(1.)).height(Size::px(height)).background(primary)
                }))
                .into_element()
        };

        Card::new("Typing INP")
            .with_meta(count)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(12.)
                    .child(percentile("P50", inp.map(|inp| inp.p50_ms)))
                    .child(percentile("P95", inp.map(|inp| inp.p95_ms)))
                    .child(percentile("P99", inp.map(|inp| inp.p99_ms))),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .spacing(14.)
                    .child(label().color(latest_color).text(latest))
                    .child(label().color(max_color).text(max)),
            )
            .child(sparkline)
            .into_element()
    }
}

/// The editor frame breakdown card.
#[derive(PartialEq)]
struct BreakdownCard {
    snapshot: State<PerformanceSnapshot>,
}

impl BreakdownCard {
    fn new(snapshot: State<PerformanceSnapshot>) -> Self {
        Self { snapshot }
    }
}

impl Component for BreakdownCard {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let (text, muted, warning) = {
            let theme = theme.read();
            (
                theme.color(ThemeColor::Text),
                theme.color(ThemeColor::TextSecondary),
                theme.color(ThemeColor::TextWarning),
            )
        };
        let row = |name: &'static str, value: Option<f64>, emphasis: bool| {
            let color = if emphasis { warning } else { text };
            let value = value.map_or_else(|| "-".to_string(), |ms| format!("{ms:.1} ms"));
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .child(label().width(Size::flex(1.)).color(muted).text(name))
                .child(
                    rect()
                        .width(Size::px(72.))
                        .horizontal()
                        .main_align(Alignment::End)
                        .child(label().color(color).text(value)),
                )
                .into_element()
        };

        let snapshot = self.snapshot.read();
        let frame_latest = snapshot.frame_latest_ms.map_or_else(
            || "frame latest -".to_string(),
            |ms| format!("frame latest {:.1} ms", ms),
        );
        let frame_p95 = snapshot
            .frame_p95_ms
            .map_or_else(|| "frame p95 -".to_string(), |ms| format!("frame p95 {:.1} ms", ms));
        let frame_count = format!("{} / {FRAME_CAPACITY} frames", snapshot.frame_count);
        let breakdown = snapshot.breakdown;

        Card::new("Editor frame breakdown")
            .with_meta(frame_count)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .spacing(14.)
                    .child(label().font_size(11.).color(text).text(frame_latest))
                    .child(label().font_size(11.).color(text).text(frame_p95)),
            )
            .child(row("Events", breakdown.map(|value| value.events_ms), false))
            .child(row("Tasks", breakdown.map(|value| value.tasks_ms), false))
            .child(row("Tree Updates", breakdown.map(|value| value.tree_ms), false))
            .child(row("Layout", breakdown.map(|value| value.layout_ms), false))
            .child(row("Render", breakdown.map(|value| value.render_ms), false))
            .child(row("Present", breakdown.map(|value| value.present_ms), false))
            .child(row("Total", breakdown.map(|value| value.total_ms), true))
            .into_element()
    }
}

/// The performance tab showing typing interaction and frame metrics.
#[derive(PartialEq)]
pub(super) struct PerformanceTab {
    probe: PerformanceProbe,
    key: DiffKey,
}

impl PerformanceTab {
    /// The tab reading snapshots from `probe`.
    pub(super) fn new(probe: PerformanceProbe) -> Self {
        Self { probe, key: DiffKey::None }
    }
}

impl KeyExt for PerformanceTab {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for PerformanceTab {
    fn render(&self) -> impl IntoElement {
        let probe = self.probe.clone();
        let mut snapshot = use_state(move || probe.snapshot());
        let poll_probe = self.probe.clone();
        use_hook(move || {
            spawn(async move {
                loop {
                    timer(REFRESH_INTERVAL).await;
                    let next = poll_probe.snapshot();
                    if next != *snapshot.peek() {
                        snapshot.set(next);
                    }
                }
            });
        });

        rect()
            .width(Size::fill())
            .height(Size::flex(1.))
            .vertical()
            .spacing(8.)
            .child(InpCard::new(snapshot))
            .child(BreakdownCard::new(snapshot))
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inp_ratings_follow_thresholds() {
        assert_eq!(inp_rating(0.0), InpRating::Good);
        assert_eq!(inp_rating(16.7), InpRating::Good);
        assert_eq!(inp_rating(16.8), InpRating::Fair);
        assert_eq!(inp_rating(50.0), InpRating::Fair);
        assert_eq!(inp_rating(50.1), InpRating::Poor);
    }
}
