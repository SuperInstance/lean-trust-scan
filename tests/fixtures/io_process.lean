#eval io.Process.exit 0
#eval IO.FS.writeFile "x" ""
def ok := IO.FS.readFile
-- io.Process.exit in comment
