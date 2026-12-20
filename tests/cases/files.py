from pathlib import Path
import os
root = Path('data')
root.mkdir(exist_ok=True)
p = root / "test.a.json"
print(p, p.parent, p.name, p.stem, p.suffixes)
print(p.write_text("你好\nalpha\n", encoding="utf8"))
print(p.read_text().splitlines(), p.exists(), os.path.getsize(p))
print(p.stat().st_size, sorted(f.name for f in root.iterdir()))
print(os.path.splitext(str(p)), os.path.join('x', 'y', '/z', 'file'))
print(p.relative_to(root), p.with_suffix(".txt"))
q = p.with_name('binary')
q.write_bytes(bytes(range(16)))
with q.open('rb') as f:
    print(f.read(2).hex(), f.seek(-2, 2), f.read().hex())
print(f.closed)
print(sorted(str(i) for i in root.glob("*.json")))
