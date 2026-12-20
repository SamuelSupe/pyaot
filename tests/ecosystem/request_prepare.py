from requests import Session, Request, Response
from requests.utils import parse_header_links, get_encoding_from_headers
from requests.structures import CaseInsensitiveDict
from requests.cookies import RequestsCookieJar
import io
with Session() as session:
    session.trust_env = False
    session.headers.update({'X-Client': 'agent'})
    session.cookies.set("sid", "42", domain="example.org", path="/")
    req = session.prepare_request(Request("POST", "https://example.org/a b", params=[("q","中文"),("q", "a/b")],
                                          json={"value": [2,True,None]}))
    print(req.method, req.url, req.path_url)
    print(req.headers['x-client'], req.headers.get('Cookie'), req.headers['Content-Type'])
    print(req.body, req.headers['content-length'])
    print(session.prepare_request(Request("GET", "https://bücher.example/")).url)
headers = CaseInsensitiveDict({"Content-Type":"text/html; charset=utf-8"})
print(get_encoding_from_headers(headers))
print(parse_header_links('<https://example.org/p2>; rel="next"'))
response = Response()
response.status_code = 201
response.headers = headers
response.encoding = 'utf-8'
response.raw = io.BytesIO('{"body":"好的"}'.encode())
print(response.ok, response.json(), response.text)

