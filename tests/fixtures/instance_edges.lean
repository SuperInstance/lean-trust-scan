-- 1 single line instance
instance i1 : C := sorry
-- 2 indented instance
  instance i2 : C := sorry
-- 3 multiline header continuation at col 0
instance i3 :
C := sorry
-- 4 attribute same line
@[simp] instance i4 : C := sorry
-- 5 scoped instance
scoped instance i5 : C := sorry
-- 6 non-trailing have; sorry
instance i6 : C := have := h; sorry
-- 7 by sorry
instance i7 : C := by
  sorry
-- 8 plain theorem sorry
theorem t1 : False := sorry
-- 9 local instance
local instance i9 : C := sorry
-- 10 multiline header indented continuation
instance i10 :
  C := sorry
