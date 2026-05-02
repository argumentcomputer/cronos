/-
  Cronos Lean API.

  Opaque declarations for the `cronos` Rust profiler. Each `clock(tag)` call on
  the Rust side stops or starts a labeled timer; pair them up around the work
  you want to measure.

  Streaming and RAM tracking are independent toggles. RAM tracking samples
  `/proc/self/status` (Linux only) on each `clock(tag)` call, so the timeline
  and streaming output report net RSS deltas plus the running peak per stage.
-/

module

public section

namespace Cronos

/-- Pair-mark a labeled timer from Lean. The first call with a given tag
    starts the run; the matching second call closes it. Calling a tag a
    third time (after `Finished`) panics on the Rust side. -/
@[extern "rs_cronos_clock"]
opaque rsClock : @& String → IO Unit

/-- Dump the global timeline collected by `cronos::clock(...)` calls inside
    Rust crates that depend on `cronos` (multi-stark, ix_rs, etc.). -/
@[extern "rs_cronos_print"]
opaque rsPrint : IO Unit

/-- Enable streaming mode: every completed `cronos::clock(tag)` prints a
    one-line `[cronos] <tag>: <duration>` to stderr immediately, in addition
    to the buffered timeline `rsPrint` dumps at the end. -/
@[extern "rs_cronos_streaming_enable"]
opaque rsStreamingEnable : IO Unit

/-- Disable streaming mode. -/
@[extern "rs_cronos_streaming_disable"]
opaque rsStreamingDisable : IO Unit

/-- Enable RAM tracking: every completed `cronos::clock(tag)` records process
    RSS so the streaming output and final timeline include per-stage net
    deltas plus the running peak. Off by default — costs one `read()` per
    clock call. Linux only; non-Linux samples report zero. -/
@[extern "rs_cronos_ram_enable"]
opaque rsRamEnable : IO Unit

/-- Disable RAM tracking. -/
@[extern "rs_cronos_ram_disable"]
opaque rsRamDisable : IO Unit

end Cronos

end
