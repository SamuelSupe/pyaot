import urllib3
from urllib3.util import Retry, Timeout, parse_url
from urllib3.response import HTTPResponse
import io, gzip
print(parse_url('HTTP://Example.COM:8080/a/../b c?q=abc#x').url)
retry = Retry(total=3, backoff_factor=0.125, status_forcelist=[503])
print(retry.is_retry("GET",503), retry.is_retry("POST",503))
for i in range(2):
    retry = retry.increment(method="GET", url="/events", error=OSError("busy"))
    print(retry.total, len(retry.history), retry.get_backoff_time())
print(Timeout(connect=2, read=3).read_timeout)
body = gzip.compress(b'line\n' * 1024, mtime=0)
response = HTTPResponse(body=io.BytesIO(body), status=200, headers={"Content-Encoding": "gzip"},
                        preload_content=False, decode_content=True)
print(response.read(7), len(b''.join(response.stream(57))))
print(urllib3.util.make_headers(keep_alive=True, accept_encoding=["gzip", "deflate"]))

