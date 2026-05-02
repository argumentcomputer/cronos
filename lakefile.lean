import Lake
open System Lake DSL

package cronos where
  version := v!"0.1.0"

require LSpec from git
  "https://github.com/argumentcomputer/LSpec" @ "d3c15b93a1dd4e7c8d5c0c3825c9555737e55c3e"

/-! ## FFI

The Rust static library is built only when this package is the top-level
build (e.g. running cronos's own test driver). Downstream consumers like
`ix` already bundle the cronos `extern "C"` symbols into their own staticlib
via the `lean-ffi` Cargo feature, so they import `Cronos` for the Lean-side
declarations without pulling in this `target`.

Using a named `target` (instead of `extern_lib`) keeps the staticlib scoped
to the test executable that explicitly references it via `moreLinkObjs`.
-/

target cronos_rs pkg : FilePath := do
  proc { cmd := "cargo" , args := #["build", "--release", "--features", "lean-ffi"] , cwd := pkg.dir } (quiet := true)
  inputBinFile $ pkg.dir / "target" / "release" / nameToStaticLib "cronos"

@[default_target]
lean_lib Cronos

lean_lib Tests

@[test_driver]
lean_exe CronosTests where
  root := `Tests.Main
  moreLinkObjs := #[cronos_rs]
