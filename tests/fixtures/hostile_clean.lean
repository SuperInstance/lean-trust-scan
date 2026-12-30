-- comments with hazards: #eval sorry axiom unsafe native_decide run_cmd macro elab
/- block /- nested #eval sorry -/ still #eval -/
/-- doc: sorry #eval @[extern] -/
def s1 : String := "sorry #eval run_cmd \" axiom"
def s2 : String := r#"sorry #eval " quote in raw"#
def s3 : String := r##"a "# not closed sorry"##
def c1 : Char := 's'
def c2 : Char := '\''
def c3 : Char := '"'
def «sorry» : Nat := 1
def my_sorry : Nat := 1
def Foo.sorry : Nat := 1
def «#eval» : Nat := 1
