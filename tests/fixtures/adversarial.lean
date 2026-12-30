-- Adversarial fixture: hazards inside comments, strings, char literals,
-- raw strings and identifiers must produce ZERO findings.
-- Decoys: sorry axiom native_decide implemented_by @[extern] unsafe macro elab
-- run_cmd #guard_msgs #print axioms add_decl_doc sorryAx admit panic #eval
/- Block comment: sorry axiom native_decide implemented_by extern unsafe
   #guard_msgs #print axioms add_decl_doc sorryAx admit panic #eval
   /- nested: sorry set_option maxSynthPendingDepth 1 modifyEnv setMainModule
      auxLemmasExt Match.matcherExt sparseCasesOnCacheExt setState -/
   still inside: sorry native_decide
-/
/-- Doc comment: sorry axiom native_decide @[extern] unsafe -/
def my_sorry := 1
def sorry_free := 2
def sorry' := 3
def axiom_foo := 4
def native_decide_test := 5
def implemented_by_x := 6
def extern_all := 7
def unsafe' := 8
def run_cmd_x := 9
def add_decl_doc_x := 10
def sorryAx_extra := 11
def my_sorryAx := 12
def admit_foo := 13
def panic_free := 14
def new_file_uses := 15
def «sorry» := 16
def «axiom» := 17
def «native_decide» := 18
def dot_sorry := Foo.sorry
def dot_axiom := Foo.axiom
def dot_native := Foo.native_decide
def s1 := "sorry axiom native_decide implemented_by @[extern] unsafe macro elab run_cmd #guard_msgs #print axioms add_decl_doc sorryAx admit panic #eval set_option maxSynthPendingDepth 1 modifyEnv"
def s2 := "escaped \" sorry \" and \\ sorry"
def s3 := r"sorry axiom native_decide #guard_msgs"
def s4 := r#"sorry "quoted" axiom"#
def c1 := 's'
def c2 := '\n'
def c3 := '\''
-- trust-scan: ignored comment; the directive only suppresses for real when it says ignore
-- sorry in a line comment
