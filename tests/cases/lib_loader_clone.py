import importlib.util, html.parser
spec = importlib.util.find_spec('html.parser')
copy = importlib.util.module_from_spec(spec)
spec.loader.exec_module(copy)
print(copy.__name__, copy.__package__, type(copy).__name__)
print(copy.HTMLParser is html.parser.HTMLParser, copy.HTMLParser.__module__)
print(copy.HTMLParser.feed.__globals__ is vars(copy))
copy.starttagopen = 'different'
print(copy.HTMLParser.feed.__globals__['starttagopen'], html.parser.starttagopen != 'different')

