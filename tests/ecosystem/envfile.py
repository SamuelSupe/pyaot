from dotenv import dotenv_values
from dotenv.parser import parse_stream
from io import StringIO
source = """NAME=example
URL=https://${NAME}.org
export EMPTY=""
KEY='value # literal'
NO_VALUE
"""
print(dict(dotenv_values(stream=StringIO(source))))
print([(b.key,b.value,b.error) for b in parse_stream(StringIO(source))])
