from pygments.formatter import Formatter
from pygments.lexer import RegexLexer
from pygments.token import Keyword, Name, Whitespace


class CommandLexer(RegexLexer):
    name = "Paint command"
    aliases = ["paint-command"]
    tokens = {"root": [(r"paint\b", Keyword), (r"\s+", Whitespace), (r"\w+", Name)]}


class SummaryFormatter(Formatter):
    name = "Paint summary"
    aliases = ["paint-summary"]

    def format_unencoded(self, tokensource, outfile):
        for token, value in tokensource:
            if token not in Whitespace:
                outfile.write(f"{token}={value}\n")
