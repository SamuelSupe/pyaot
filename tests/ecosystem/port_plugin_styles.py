from pygments import highlight
from pygments.lexers import get_lexer_by_name
from pygments.formatters import get_formatter_by_name

lexer = get_lexer_by_name('paint-command')
formatter = get_formatter_by_name('paint-summary')
print(lexer.name, formatter.name)
print(highlight("paint 蓝色\npaint red", lexer, formatter), end="")
