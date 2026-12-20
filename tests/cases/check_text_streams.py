from pathlib import Path
import io
import sys
file = Path("内容.txt")
file.write_bytes("甲😀\r\n乙\r丙\n끝".encode())
with file.open("r", encoding="utf-8") as stream:
    print(stream.read(1), stream.read(1), repr(stream.read(1)))
    print(repr(stream.readline()), repr(stream.read()), stream.newlines)
    print(stream.seek(0),repr(stream.read()))
for newline in (None, "", "\r", "\n", "\r\n"):
    with file.open(newline=newline) as stream:
        print(repr(newline),list(stream))
    with io.StringIO("abc\rdef\nXYZ\r\n", newline=newline) as buf:
        print(repr(buf.getvalue()),list(buf))
out = io.StringIO()
old = sys.stdout
try:
    sys.stdout = out
    print("中文", 42, sep=" * ", flush=True)
finally:
    sys.stdout = old
print(out.tell(),repr(out.getvalue()))
out.seek(1)
out.write("🙂")
out.truncate(4)
print(repr(out.getvalue()),out.tell())
inp = io.StringIO("αβ\n")
old = sys.stdin
try:
    sys.stdin = inp
    print(input())
    try:
        input()
    except EOFError:
        print("EOF")
finally:
    sys.stdin = old
with file.open("w+", encoding="utf-8", newline="\r\n") as stream:
    print(stream.write("hi\nbye"))
    stream.seek(0)
    print(stream.read(3), stream.read(7))
print(file.read_bytes())
print(stream.closed)
try:
    stream.readline()
except ValueError:
    print("closed")
