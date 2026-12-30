-- comment with /- block opener that must not mask anything: /- -/ sorry
/- block /- nested #eval sorry -/ still #eval -/
def s := "string with /- and sorry and a quote"
def c := '"'
def r := r#"raw /- sorry "quote""#
namespace A
def a : Nat := 1
end A -- done
@[simp] theorem t : True := trivial
attribute [simp] t
def «sorry» : Nat := 1
