from urllib.request import pathname2url, url2pathname, urlopen
from urllib.error import URLError
from pathlib import Path
for path in ['hello a/b','/tmp/s p','//local/x','/é/数据?#.csv']:
    print(pathname2url(path),url2pathname(pathname2url(path,add_scheme=True),require_scheme=True))
for url in ['http://example.com/foo','file://remote/a']:
    try: Path.from_uri(url)
    except ValueError as e: print(str(e))
p = Path('test 文件')
p.write_bytes(b'hello')
with urlopen(p.absolute().as_uri()) as f:
    print(f.read(),f.info().get('Content-Length'),f.getcode())
with urlopen('data:text/plain;base64,SGVsbG8=') as f:
    print(f.read(),f.headers.get_content_type(),f.status)
with urlopen('data:,a%20b') as f:
    print(f.read(),f.headers.get_content_charset())

