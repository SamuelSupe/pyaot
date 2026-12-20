from pygments import highlight, lex
from pygments.lexers import PythonLexer, get_lexer_by_name
from pygments.formatters import HtmlFormatter
from pygments.token import Name
text = 'def greet(name):\n    return f"你好, {name}"\n'
print([(str(t), value) for t, value in lex(text, PythonLexer()) if t in Name])
print(highlight(text, get_lexer_by_name('python'), HtmlFormatter(nowrap=True)).strip())

