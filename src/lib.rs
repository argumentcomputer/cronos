#[cfg(feature = "lean-ffi")]
mod lean_ffi;

use once_cell::sync::OnceCell;
use rustc_hash::FxHashMap;
use std::{
    cmp::Ordering,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering as AtomicOrdering},
    },
    time::Instant,
};
use terminal_size::{Width, terminal_size};

static STREAMING: AtomicBool = AtomicBool::new(false);
static STREAM_FIRST: AtomicBool = AtomicBool::new(true);
static RAM: AtomicBool = AtomicBool::new(false);

/// Toggle streaming mode. When enabled, every `clock(tag)` call that
/// completes a run prints `[cronos] <tag>: <duration>` to stderr, in
/// addition to the buffered timeline that [`print`] dumps at the end.
pub fn set_streaming(enabled: bool) {
    STREAMING.store(enabled, AtomicOrdering::Relaxed);
    if enabled {
        STREAM_FIRST.store(true, AtomicOrdering::Relaxed);
    }
}

/// Toggle RAM tracking. When enabled, every `clock(tag)` samples
/// `/proc/self/status` (Linux only) so streaming output and the [`print`]
/// timeline include net RSS deltas and the running peak per stage.
///
/// Off by default — sampling adds a `read()` per clock call.
pub fn set_ram(enabled: bool) {
    RAM.store(enabled, AtomicOrdering::Relaxed);
}

/// Snapshot of process resident-set size, in kilobytes.
///
/// `current` is `VmRSS` (live RSS at sample time); `peak` is `VmHWM` (the
/// highest RSS the process has reached since it started). Both are zero on
/// non-Linux platforms — there's no portable equivalent of `/proc/self/status`
/// and the Aiur benchmarks we care about run on Linux.
#[derive(Clone, Copy, Default)]
struct RssSample {
    current_kb: u64,
    peak_kb: u64,
}

enum Run {
    Started(Instant, RssSample),
    Finished {
        start: Instant,
        end: Instant,
        start_rss: RssSample,
        end_rss: RssSample,
    },
}

#[derive(Default)]
struct Experiment {
    start: Option<Instant>,
    runs: FxHashMap<String, Run>,
}

static EXPERIMENT: OnceCell<Arc<Mutex<Experiment>>> = OnceCell::new();

fn get_experiment() -> MutexGuard<'static, Experiment> {
    EXPERIMENT
        .get_or_init(|| Arc::new(Mutex::new(Experiment::default())))
        .lock()
        .expect("Failed to acquire lock")
}

/// Records or updates timing events for a labeled operation in a global
/// experiment tracker.
///
/// This function is used to mark the **start** or **end** of a timed operation
/// identified by `tag`.
/// - On the **first call** with a given `tag`, it records a `Run::Started` event.
/// - On the **second call** with the same `tag`, it updates the event to
///   `Run::Finished` (with start/end times).
/// - Panics if a `tag` is called more than twice (i.e., already finished).
///
/// # Global State
/// The timing data is stored in a thread-safe global [`Experiment`] (accessed
/// via [`Arc`] + [`Mutex`]).
///
/// The experiment's global start time is set on the first call to `clock`.
///
/// # Panics
/// - If a `tag` is used after it has already been marked `Finished`.
/// - If the global [`Mutex`] is poisoned by another thread.
///
/// # Example
/// ```rust
/// cronos::clock("work"); // Start tracking "work"
/// // Do some work
/// cronos::clock("work"); // Finish tracking "work" (start → end)
/// ```
///
/// # Performance
/// - Uses [`FxHashMap`] for efficient string-keyed lookups.
/// - Locks the global [`Mutex`] briefly during updates.
pub fn clock(tag: impl AsRef<str>) {
    let mut experiment = get_experiment();
    let now = Instant::now();
    let rss = if RAM.load(AtomicOrdering::Relaxed) {
        read_rss()
    } else {
        RssSample::default()
    };
    if experiment.start.is_none() {
        experiment.start = Some(now);
    }
    let tag = tag.as_ref();
    if let Some(run) = experiment.runs.get_mut(tag) {
        match run {
            Run::Finished { .. } => panic!("{tag} is already finished."),
            Run::Started(start, start_rss) => {
                let duration_ns = (now - *start).as_nanos();
                let start_rss = *start_rss;
                let start_instant = *start;
                *run = Run::Finished {
                    start: start_instant,
                    end: now,
                    start_rss,
                    end_rss: rss,
                };
                if STREAMING.load(AtomicOrdering::Relaxed) {
                    let prefix = if STREAM_FIRST.swap(false, AtomicOrdering::Relaxed) {
                        "\n"
                    } else {
                        ""
                    };
                    eprintln!(
                        "{prefix}[cronos] {tag}: {}{}",
                        format_duration(duration_ns),
                        format_rss_delta(start_rss, rss),
                    );
                }
            }
        }
    } else {
        experiment
            .runs
            .insert(tag.to_string(), Run::Started(now, rss));
    }
}

/// Sample current and peak RSS from `/proc/self/status`. Returns zeros on
/// non-Linux platforms or if the file isn't readable.
#[cfg(target_os = "linux")]
fn read_rss() -> RssSample {
    let Ok(s) = std::fs::read_to_string("/proc/self/status") else {
        return RssSample::default();
    };
    let mut sample = RssSample::default();
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            sample.current_kb = parse_kb(rest);
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            sample.peak_kb = parse_kb(rest);
        }
    }
    sample
}

#[cfg(not(target_os = "linux"))]
fn read_rss() -> RssSample {
    RssSample::default()
}

#[cfg(target_os = "linux")]
fn parse_kb(s: &str) -> u64 {
    s.trim()
        .split_ascii_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// `12.30 GiB` style units; input in kilobytes.
#[allow(clippy::cast_precision_loss)]
fn format_bytes(kb: u64) -> String {
    let kb_f = kb as f64;
    if kb < 1024 {
        format!("{kb_f:.2} KiB")
    } else if kb < 1024 * 1024 {
        format!("{:.2} MiB", kb_f / 1024.0)
    } else {
        format!("{:.2} GiB", kb_f / (1024.0 * 1024.0))
    }
}

/// Signed delta between two RSS readings, formatted with a leading sign.
#[allow(clippy::cast_possible_wrap)]
fn format_signed_kb(start_kb: u64, end_kb: u64) -> String {
    let delta = (end_kb as i64) - (start_kb as i64);
    let sign = if delta >= 0 { "+" } else { "-" };
    let mag = delta.unsigned_abs();
    format!("{sign}{}", format_bytes(mag))
}

/// Per-clock RSS suffix for streaming output: `  ── RAM Δ +X peak Y`. Empty
/// when no sample is available (RAM tracking disabled or non-Linux).
fn format_rss_delta(start: RssSample, end: RssSample) -> String {
    let column = format_rss_column(start, end);
    if column.is_empty() {
        String::new()
    } else {
        format!("  ── {column}")
    }
}

#[allow(clippy::cast_precision_loss)]
fn format_duration(nanos: u128) -> String {
    if nanos < 1_000 {
        format!("{nanos}ns")
    } else if nanos < 1_000_000 {
        format!("{:.2}μs", nanos as f64 / 1_000.0)
    } else if nanos < 1_000_000_000 {
        format!("{:.2}ms", nanos as f64 / 1_000_000.0)
    } else if nanos < 60_000_000_000 {
        format!("{:.2}s", nanos as f64 / 1_000_000_000.0)
    } else if nanos < 3_600_000_000_000 {
        let secs = nanos as f64 / 1_000_000_000.0;
        format!("{:.2}m", secs / 60.0)
    } else {
        let secs = nanos as f64 / 1_000_000_000.0;
        format!("{:.2}h", secs / 3_600.0)
    }
}

struct RunStats<'a> {
    tag: &'a str,
    tag_len: usize,
    to_start_ns: u128,
    duration_ns: u128,
    duration_fmt: String,
    duration_fmt_len: usize,
    start_rss: RssSample,
    end_rss: RssSample,
}

/// Prints a visual timeline of all completed experiment runs to the terminal.
///
/// Displays a horizontal bar chart showing:
/// - Relative timing of each run (position along the x-axis)
/// - Duration of each run (length of the bar)
/// - Absolute durations in human-readable format
///
/// # Behavior
/// - Only prints if:
///   * A TTY is detected (via `terminal_size()`)
///   * At least one experiment has been started (`clock(<tag>)` called)
///   * All tracked tags have been properly finished
/// - Automatically scales the timeline to fit the terminal width
/// - Includes a summary bar for the total experiment duration
///
/// # Panics
/// - If any tracked tag hasn't been finished (missing `clock(<tag>)` call)
/// - If terminal width would cause arithmetic overflow (extremely unlikely)
///
/// # Example Output
/// ```text
///         │1.62s   ├─────────────────────────────────────────────────────────┤
/// s1commit│302.69ms├──────────┤
/// s2traces│37.97ms            ├┤
/// s2commit│196.21ms            ├──────┤
/// qcommit │527.96ms                   ├──────────────────┤
/// qeval-0 │135.20ms                   ├───┤
/// qeval-1 │73.02ms                              ├─┤
/// open    │554.95ms                                      ├───────────────────┤
/// ```
pub fn print() {
    let Some((Width(terminal_width), _)) = terminal_size() else {
        return; // No TTY available
    };

    // Gather data from runs
    let experiment = get_experiment();
    let Some(experiment_start) = experiment.start else {
        return; // No experiment performed
    };
    let mut experiment_end = experiment_start;
    let mut biggest_tag_len = 0;
    let mut biggest_duration_fmt_len = 0;
    let mut max_peak_kb: u64 = 0;
    let mut any_rss = false;
    let mut finished_runs = Vec::with_capacity(experiment.runs.len());
    for (tag, run) in &experiment.runs {
        let tag_len = tag.chars().count();
        biggest_tag_len = biggest_tag_len.max(tag_len);
        let Run::Finished {
            start,
            end,
            start_rss,
            end_rss,
        } = run
        else {
            panic!("{tag} is not finished.");
        };
        if end > &experiment_end {
            experiment_end = *end; // .max wouldn't avoid this copy
        }
        let duration_ns = (*end - *start).as_nanos();
        let duration_fmt = format_duration(duration_ns);
        let duration_fmt_len = duration_fmt.chars().count();
        biggest_duration_fmt_len = biggest_duration_fmt_len.max(duration_fmt_len);
        max_peak_kb = max_peak_kb.max(end_rss.peak_kb);
        if end_rss.peak_kb != 0 || end_rss.current_kb != 0 || start_rss.current_kb != 0 {
            any_rss = true;
        }
        let stats = RunStats {
            tag,
            tag_len,
            to_start_ns: (*start - experiment_start).as_nanos(),
            duration_ns,
            duration_fmt,
            duration_fmt_len,
            start_rss: *start_rss,
            end_rss: *end_rss,
        };
        finished_runs.push(stats);
    }
    let experiment_duration_ns = (experiment_end - experiment_start).as_nanos();
    let experiment_duration_fmt = format_duration(experiment_duration_ns);
    let experiment_duration_fmt_len = experiment_duration_fmt.chars().count();
    biggest_duration_fmt_len = biggest_duration_fmt_len.max(experiment_duration_fmt_len);

    // Push the stats for the full experiment and then sort
    finished_runs.push(RunStats {
        tag: "",
        tag_len: 0,
        to_start_ns: 0,
        duration_ns: experiment_duration_ns,
        duration_fmt: experiment_duration_fmt,
        duration_fmt_len: experiment_duration_fmt_len,
        start_rss: RssSample::default(),
        end_rss: RssSample {
            current_kb: 0,
            peak_kb: max_peak_kb,
        },
    });
    finished_runs.sort_by(|a, b| {
        if a.to_start_ns < b.to_start_ns {
            Ordering::Less
        } else if a.to_start_ns == b.to_start_ns {
            b.duration_ns.cmp(&a.duration_ns)
        } else {
            Ordering::Greater
        }
    });

    // Print the duration bars first — same layout as before, no RAM column.
    let width = // Consider the vertical pipe that separates tags and durations
        (terminal_width as usize).saturating_sub(biggest_tag_len + biggest_duration_fmt_len + 1);
    let width_u128 = width as u128;
    let transform = |x: u128| (x * width_u128).div_ceil(experiment_duration_ns);
    for run in &finished_runs {
        let bar_pos = usize::try_from(transform(run.to_start_ns)).unwrap();
        let bar_len = usize::try_from(transform(run.duration_ns)).unwrap();

        let bar = match bar_len {
            0 => "│".to_string(),
            1 => "┃".to_string(),
            _ => format!("├{}┤", "─".repeat(bar_len - 2)),
        };

        println!(
            "{}{}│{}{}{}{bar}",
            run.tag,
            " ".repeat(biggest_tag_len - run.tag_len),
            run.duration_fmt,
            " ".repeat(biggest_duration_fmt_len - run.duration_fmt_len),
            " ".repeat(bar_pos.saturating_sub(1)),
        );
    }

    // RAM stats go in a separate block below the timeline, in the same row
    // order, so the bars stay legible.
    if any_rss {
        print_ram_stats(&finished_runs, biggest_tag_len, max_peak_kb);
    }
}

fn print_ram_stats(runs: &[RunStats<'_>], biggest_tag_len: usize, max_peak_kb: u64) {
    let mut delta_fmts = Vec::with_capacity(runs.len());
    let mut peak_fmts = Vec::with_capacity(runs.len());
    let mut biggest_delta_len = 0;
    for run in runs {
        let (delta, peak) = if run.tag.is_empty() {
            // Summary row: no per-stage delta, just the run-wide peak.
            (String::new(), format!("peak {}", format_bytes(max_peak_kb)))
        } else {
            (
                format!(
                    "Δ {}",
                    format_signed_kb(run.start_rss.current_kb, run.end_rss.current_kb),
                ),
                format!("peak {}", format_bytes(run.end_rss.peak_kb)),
            )
        };
        biggest_delta_len = biggest_delta_len.max(delta.chars().count());
        delta_fmts.push(delta);
        peak_fmts.push(peak);
    }

    println!();
    println!("RAM:");
    for (run, (delta, peak)) in runs.iter().zip(delta_fmts.iter().zip(peak_fmts.iter())) {
        println!(
            "  {}{}  {}{}  {peak}",
            run.tag,
            " ".repeat(biggest_tag_len - run.tag_len),
            delta,
            " ".repeat(biggest_delta_len - delta.chars().count()),
        );
    }
}

/// Compact RSS column for the timeline: `RAM Δ +1.70 GiB peak 12.34 GiB`.
/// Empty when no RSS data was captured (non-Linux).
fn format_rss_column(start: RssSample, end: RssSample) -> String {
    if start.current_kb == 0 && end.current_kb == 0 && end.peak_kb == 0 {
        return String::new();
    }
    format!(
        "RAM Δ {} peak {}",
        format_signed_kb(start.current_kb, end.current_kb),
        format_bytes(end.peak_kb),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        RssSample, format_bytes, format_duration, format_rss_column, format_rss_delta,
        format_signed_kb,
    };

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0.00 KiB");
        assert_eq!(format_bytes(512), "512.00 KiB");
        assert_eq!(format_bytes(2048), "2.00 MiB");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2.00 GiB");
    }

    #[test]
    fn test_format_signed_kb() {
        assert_eq!(format_signed_kb(0, 0), "+0.00 KiB");
        assert_eq!(format_signed_kb(1024, 3072), "+2.00 MiB");
        assert_eq!(format_signed_kb(3072, 1024), "-2.00 MiB");
    }

    #[test]
    fn test_format_rss_delta_empty_on_zero_sample() {
        assert_eq!(
            format_rss_delta(RssSample::default(), RssSample::default()),
            ""
        );
    }

    #[test]
    fn test_format_rss_delta_renders() {
        let s = format_rss_delta(
            RssSample {
                current_kb: 1024,
                peak_kb: 1024,
            },
            RssSample {
                current_kb: 3072,
                peak_kb: 4096,
            },
        );
        assert_eq!(s, "  ── RAM Δ +2.00 MiB peak 4.00 MiB");
    }

    #[test]
    fn test_format_rss_column() {
        let s = format_rss_column(
            RssSample {
                current_kb: 1024,
                peak_kb: 1024,
            },
            RssSample {
                current_kb: 3072,
                peak_kb: 4096,
            },
        );
        assert_eq!(s, "RAM Δ +2.00 MiB peak 4.00 MiB");
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(0), "0ns");
        assert_eq!(format_duration(1), "1ns");
        assert_eq!(format_duration(999), "999ns");

        assert_eq!(format_duration(1_000), "1.00μs");
        assert_eq!(format_duration(1_500), "1.50μs");
        assert_eq!(format_duration(999_990), "999.99μs");

        assert_eq!(format_duration(1_000_000), "1.00ms");
        assert_eq!(format_duration(1_234_567), "1.23ms");
        assert_eq!(format_duration(999_990_000), "999.99ms");

        assert_eq!(format_duration(1_000_000_000), "1.00s");
        assert_eq!(format_duration(1_500_000_000), "1.50s");
        assert_eq!(format_duration(59_990_000_000), "59.99s");

        assert_eq!(format_duration(60_000_000_000), "1.00m");
        assert_eq!(format_duration(90_000_000_000), "1.50m");
        assert_eq!(format_duration(3_599_700_000_000), "59.99m");

        assert_eq!(format_duration(3_600_000_000_000), "1.00h");
        assert_eq!(format_duration(5_400_000_000_000), "1.50h");
        assert_eq!(format_duration(86_380_000_000_000), "23.99h");
        assert_eq!(format_duration(86_400_000_000_000), "24.00h");

        assert_eq!(format_duration(1_994), "1.99μs");
        assert_eq!(format_duration(1_996), "2.00μs");
    }
}
