elab "simp" : command => do
  modifyEnv (·.setMainModule `X)
simp [foo]
theorem t (h : a = b) : a = b := by simp [h]
