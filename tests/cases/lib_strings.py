import shlex, fnmatch, html, difflib
tokens = shlex.split("""send --title "hello world" 'a b' --key=ok""")
print(tokens, shlex.join(tokens))
print(fnmatch.filter(["foo.py","run.pyi","hello.md","test_42.py"], "[ft]*.py"))
print(html.unescape("&euro; &#65; &copy &lt;b&gt;"), html.escape("'ok' & <test>"))
print(difflib.get_close_matches("aple", ["orange", "apply", "apple", "ape"]))
print(list(difflib.unified_diff(["foo\n", "bar\n"], ["foo\n", "baz\n"], fromfile="a", tofile="b")))
