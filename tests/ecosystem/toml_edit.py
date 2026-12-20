import tomlkit
raw = '# settings\nversion = 1\n[server]\nport = 8000  # original\nflags = ["stable"]\n'
document = tomlkit.parse(raw)
print(document.as_string()==raw)
document['server']['port'] += 1
document['server']['flags'].append('local')
document['server'].add('enabled', True)
print(tomlkit.dumps(document), end='')
print(document.unwrap())

