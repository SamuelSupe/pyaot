import httpx, httpcore, asyncio
def handler(req):
    print(req.method, req.url.path, req.url.params.multi_items(), req.headers.get("X-Test"), req.content)
    return httpx.Response(200, json={"items":[1,3],"text":"测试"},headers={"Set-Cookie":"id=123; Path=/"})
with httpx.Client(transport=httpx.MockTransport(handler), base_url='https://example.org/', headers={"X-Test":"Sync"}, trust_env=False) as c:
    response=c.post("path/a b",params=[("v","1"),("v","2")],json={"msg":"你好"})
    print(response.status_code,response.json(), c.cookies.get("id"))
    print(c.build_request("GET","target").headers.get("cookie"))
print(httpcore.URL('https://example.org/a?b=2').target)
async def main():
    async with httpx.AsyncClient(transport=httpx.MockTransport(handler),trust_env=False) as c:
        r = await c.get('http://example.org/api?k=v')
        print(r.text)
asyncio.run(main())

