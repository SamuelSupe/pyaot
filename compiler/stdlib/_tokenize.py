"""Token stream adapter. Lexing is native and never executes the input."""
import _lex
from token import EXACT_TOKEN_TYPES, OP, COMMENT, NL, NEWLINE, INDENT, DEDENT, ENDMARKER


def TokenizerIter(source, *, extra_tokens=False, encoding=None):
    parts=[]
    if isinstance(source,(str,bytes)):
        parts.append(source)
    else:
        while True:
            try:
                line=source()
            except StopIteration:
                break
            if not line:
                break
            parts.append(line)
    if encoding is not None:
        text=b''.join(parts).decode(encoding)
    else:
        text=''.join(parts)
    comment = None
    final = ''
    rows = text.count('\n') + int(bool(text) and not text.endswith('\n'))
    for item in _lex.tokens(text, not extra_tokens):
        if len(item) == 3:
            message, row, col = item
            lines = text.split('\n')
            line = lines[row - 1].split('\x00')[0].rstrip('\r') if row else None
            err = SyntaxError
            if message == 'unindent does not match any outer indentation level':
                err = IndentationError
                col = len(line) + 1
            elif message == 'too many levels of indentation':
                err = IndentationError
            elif message.startswith('inconsistent use of tabs'):
                err = TabError
                col = len(line) + 1
            elif message == 'unexpected EOF in multi-line statement':
                line = None
            raise err(message, ('<string>', row, col, line))
        kind, value, start, end, line = item
        if not extra_tokens:
            if kind == COMMENT:
                comment = (start, value)
                continue
            if kind == NL:
                comment = None
                final = ''
                continue
            if kind == OP:
                kind = EXACT_TOKEN_TYPES.get(value, kind)
            if kind in (INDENT, DEDENT, ENDMARKER):
                if not rows:
                    break
                if start[0] > rows:
                    line = final
                start = end = (min(rows, start[0]), -1)
                value = ''
            elif kind == NEWLINE:
                value = value.removesuffix('\n')
                if comment:
                    start, content = comment
                    value = content + value
                    comment = None
                end = (start[0], start[1] + len(value))
            final = line
        yield (kind, value, start, end, line)
