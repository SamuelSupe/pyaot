"""Exercise synchronous and asynchronous client stacks using a dedicated test CA."""
import asyncio
import http.client
import json
import ssl
import sys
import urllib.request
import httpx
import requests
import urllib3

port = int(sys.argv[1])
url = f"https://localhost:{port}"
cafile = "certdata/pycacert.pem"
ctx = ssl.create_default_context(cafile=cafile)
ctx.set_alpn_protocols(["http/1.1"])
payload = {"note": "往返", "count": 123}

def check(signature, target, data=None):
    expected = {"method": "POST" if data else "GET", "data": data,
                "url": target, "transport": True}
    if signature != expected:
        raise AssertionError((expected, signature))
    print(signature["method"], target, 'TLS', flush=True)

def standard(path):
    conn = http.client.HTTPSConnection("localhost", port, context=ctx, timeout=8)
    try:
        conn.request("GET", path)
        response = conn.getresponse()
        check(json.loads(response.read()), path)
    finally:
        conn.close()

standard("/stdlib")
with urllib.request.urlopen(url + "/url?x=1", context=ctx, timeout=8) as response:
    check(json.load(response), "/url?x=1")

with urllib3.PoolManager(ssl_context=ctx) as pool:
    response = pool.request("GET", url + "/pool", retries=False, timeout=8)
    check(json.loads(response.data), "/pool")

with requests.Session() as session:
    session.trust_env = False
    response = session.post(url + "/requests", json=payload, timeout=8, verify=cafile)
    response.raise_for_status()
    check(response.json(), "/requests", payload)

with httpx.Client(verify=ctx, trust_env=False, timeout=8) as client:
    response = client.post(url + "/httpx", json=payload)
    response.raise_for_status()
    check(response.json(), "/httpx", payload)


async def run():
    async with httpx.AsyncClient(verify=ctx, trust_env=False, timeout=8) as client:
        response = await client.get(url + "/async")
        response.raise_for_status()
        check(response.json(), "/async")


asyncio.run(run())
# Only the DNS name localhost is in the certificate, not the numeric address.
conn = http.client.HTTPSConnection("127.0.0.1", port, context=ctx, timeout=8)
try:
    conn.request("GET", "/never")
except ssl.SSLCertVerificationError as exc:
    print("certificate refused", exc.verify_code, flush=True)
else:
    raise AssertionError("expected verification failure")
finally:
    conn.close()
standard("/stop")
