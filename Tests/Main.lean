import Tests.Cronos
import Std.Data.HashMap

def main (args : List String) : IO UInt32 := do
  let suites : Std.HashMap String (List LSpec.TestSeq) := .ofList [
    ("ffi", Tests.Cronos.ffiSuite),
  ]
  LSpec.lspecIO suites args
