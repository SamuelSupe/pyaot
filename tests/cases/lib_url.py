from urllib.parse import urlsplit, urlunparse, urlparse, urljoin, urlencode, parse_qs, parse_qsl, quote, unquote, urldefrag
target = urlsplit("https://User:pwd@[2001:db8::1]:8443/a?x=1#ok")
print(target, target.hostname, target.port, target.username, target.password)
print(target._replace(path="/next").geturl())
print(urlparse(b"ftp://host/path;key?v=a").geturl())
print(urljoin("https://example.org/x/y?old", "../dir/z?t=2#hi"))
print(urldefrag("https://example.org#a"))
print(quote("a b/中?"), unquote("a%20b/%E4%B8%AD%3F"))
query = urlencode({"name": "上海", "term": ["a b", "&"]}, doseq=True)
print(query, parse_qs(query), parse_qsl("x=&y=3&x=5", keep_blank_values=True))
try:
    urlsplit("http://host:123456/").port
except ValueError:
    print("invalid port")
