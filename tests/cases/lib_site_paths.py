import contextlib, io, os, sys, site
print(sys.flags.no_site, site.ENABLE_USER_SITE)
os.environ["PYTHONUSERBASE"] = "/srv/sample"
site.USER_BASE = site.USER_SITE = None
print(site.getuserbase(), site.getusersitepackages())
print(site.getsitepackages(["/usr/local", "/usr/local", "/opt/test"]))
saved = sys.path[:]
try:
    os.mkdir("sample")
    os.mkdir("sample/content")
    with open("sample/search.pth", "w", encoding="utf-8") as fd:
        fd.write("# comment\ncontent\nmissing\ncontent\n")
    sys.path[:] = []
    diagnostics = io.StringIO()
    with contextlib.redirect_stderr(diagnostics):
        site.addsitedir("sample")
        site.addsitedir("sample")
    print(diagnostics.getvalue().replace(os.getcwd(), "<cwd>").splitlines())
    print([os.path.relpath(entry) for entry in sys.path])
    print(site.makepath("sample", "content")[0] == sys.path[-1])
finally:
    sys.path[:] = saved
