import Mathlib

axiom bad_axiom : False

theorem t_sorry : False := sorry

instance bad_instance : Inhabited Nat := sorry

theorem t_admit : False := by admit

theorem t_native : True := by native_decide

@[implemented_by goodImpl] def impl : Nat := 1

def goodImpl : Nat := 1

@[extern "c_impl"] opaque ext : Nat

unsafe def danger : Nat := 1

theorem t_sorryAx : False := sorryAx _

#guard_msgs in #check Nat

#print axioms goodImpl

run_cmd pure ()

add_decl_doc goodImpl

macro "my_macro" : tactic => `(tactic| trivial)

elab "my_elab" : command => pure ()

theorem t_panic : True := by
  exact panic "boom"

#eval 1 + 1

set_option maxSynthPendingDepth 1
set_option autoImplicit true
set_option maxHeartbeats 400000
set_option linter.all false
set_option autoImplicit false
set_option backward.isDefEq.respectTransparency false

section
open Lean Meta
open private Match.matcherExt from Lean.Meta.Match.Match
open private sparseCasesOnCacheExt from Lean.Meta.Constructions.SparseCasesOn

elab "new_file" m:(ppSpace ident)? : command => do
  if let some m := m then modifyEnv (·.setMainModule m.getId)
  modifyEnv (auxLemmasExt.setState · {})
  modifyEnv (Match.matcherExt.setState · {})
  modifyEnv (sparseCasesOnCacheExt.setState · {})
end

new_file
new_file
new_file
