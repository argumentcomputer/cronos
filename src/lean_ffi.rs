//! Lean FFI shims. Compiled in via the `lean-ffi` feature so cronos's regular
//! Rust consumers (e.g. multi-stark) don't pay for the lean-ffi crate.

use lean_ffi::object::{LeanBorrowed, LeanIOResult, LeanOwned, LeanString};

/// Pair-mark a clock tag from Lean. First call starts the run, the matching
/// second call closes it. Mirrors `Cronos.rsClock : @& String → IO Unit`.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_clock(tag: LeanString<LeanBorrowed<'_>>) -> LeanIOResult<LeanOwned> {
    let tag = tag.to_string();
    crate::clock(tag);
    LeanIOResult::ok(LeanOwned::box_usize(0))
}

/// Dump the global cronos timeline. Mirrors `Cronos.rsPrint : IO Unit`.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_print() -> LeanIOResult<LeanOwned> {
    crate::print();
    LeanIOResult::ok(LeanOwned::box_usize(0))
}

/// Enable streaming: each completed `clock(tag)` prints a one-liner.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_streaming_enable() -> LeanIOResult<LeanOwned> {
    crate::set_streaming(true);
    LeanIOResult::ok(LeanOwned::box_usize(0))
}

/// Disable streaming.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_streaming_disable() -> LeanIOResult<LeanOwned> {
    crate::set_streaming(false);
    LeanIOResult::ok(LeanOwned::box_usize(0))
}

/// Enable RAM tracking: each `clock(tag)` samples `/proc/self/status` so the
/// streaming output and timeline include net RSS deltas plus the running peak.
/// Off by default — costs one `read()` per clock call. Linux only.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_ram_enable() -> LeanIOResult<LeanOwned> {
    crate::set_ram(true);
    LeanIOResult::ok(LeanOwned::box_usize(0))
}

/// Disable RAM tracking.
#[unsafe(no_mangle)]
extern "C" fn rs_cronos_ram_disable() -> LeanIOResult<LeanOwned> {
    crate::set_ram(false);
    LeanIOResult::ok(LeanOwned::box_usize(0))
}
