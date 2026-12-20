for label in ("www.python.org.", "例子.测试。", "mañana.com", "ß.de", "e\u0301。İ", "παράδειγμα.δοκιμή", "اللغة.العربية", "A〇b.com", ""):
    encoded = label.encode("IDNA")
    print(encoded, encoded.decode("idna"))
for word in [".x", "a..b", "a"*64, "aא1", "אaא", "\u202e.example"]:
    try:
        print(word.encode("idna"))
    except UnicodeError as exc:
        print(type(exc).__name__, exc.start, exc.end, exc.reason)

