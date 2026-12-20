import markdown, html.parser
from markdown_it import MarkdownIt
doc = '# 标题\n\n[link](https://example.org/a) & **bold**\n\n|a|b|\n|---|---|\n|1|2|\n\n```py\nprint(3)\n```\n'
print(markdown.markdown(doc,extensions=['tables','fenced_code']))
parser = MarkdownIt().enable('table')
print(parser.render(doc))
print([(t.type, t.map) for t in parser.parse(doc)])

