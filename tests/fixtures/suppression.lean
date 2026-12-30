theorem suppressed_inline : False := sorry -- trust-scan: ignore[sorry] fixture reason
theorem active_next : False := sorry
-- trust-scan: ignore[sorry] reason: suppress the next code line
theorem suppressed_by_prev : False := sorry
-- trust-scan: ignore[axiom]
axiom suppressed_axiom : False
axiom active_axiom : False
theorem wrong_kind : False := sorry -- trust-scan: ignore[axiom]
-- trust-scan: ignore[free-form reason]
theorem suppressed_by_reason : False := sorry
