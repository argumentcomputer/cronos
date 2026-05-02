/-
  Lean-side tests for the `cronos` FFI surface.

  We can't observe the buffered timeline from Lean (it prints to stdout,
  not returned), so the tests focus on what the FFI guarantees: every
  Lean-callable shim returns cleanly and pairs of `rsClock tag` calls
  don't crash. Output assertions live on the Rust side as unit tests.
-/

module

public import Cronos
public import LSpec

open LSpec

namespace Tests.Cronos

/-! Smoke tests for each toggle: enable, disable, and round-trip without
    crashing. These exist because `EStateM.Result` from a panicking FFI shim
    would surface as a `Lean.Internal.IO.Error` here. -/
def toggleTests : TestSeq :=
  .individualIO "rsStreamingEnable" none (do
    Cronos.rsStreamingEnable
    pure (true, 0, 0, none)) .done ++
  .individualIO "rsStreamingDisable" none (do
    Cronos.rsStreamingDisable
    pure (true, 0, 0, none)) .done ++
  .individualIO "rsRamEnable" none (do
    Cronos.rsRamEnable
    pure (true, 0, 0, none)) .done ++
  .individualIO "rsRamDisable" none (do
    Cronos.rsRamDisable
    pure (true, 0, 0, none)) .done

/-- Pair-marking a clock from Lean: first call starts, second closes. Both
    should return `()` cleanly. The buffered timeline keeps the entry; later
    `rsPrint` would render it. -/
def clockTests : TestSeq :=
  .individualIO "rsClock pair (start/finish)" none (do
    Cronos.rsClock "lean-test-pair"
    Cronos.rsClock "lean-test-pair"
    pure (true, 0, 0, none)) .done ++
  .individualIO "rsClock with unicode tag" none (do
    Cronos.rsClock "stage/Δ"
    Cronos.rsClock "stage/Δ"
    pure (true, 0, 0, none)) .done

/-- `rsPrint` is callable; it routes to a writer that early-returns on no-TTY
    or empty experiment. We just want to confirm the FFI doesn't blow up. -/
def printTests : TestSeq :=
  .individualIO "rsPrint after clock pairs" none (do
    Cronos.rsClock "print-test-stage"
    Cronos.rsClock "print-test-stage"
    Cronos.rsPrint
    pure (true, 0, 0, none)) .done

public def ffiSuite : List TestSeq := [
  group "Toggles" toggleTests,
  group "Clock pairs" clockTests,
  group "Print" printTests,
]

end Tests.Cronos
