import pathspec
rules=['*.pyc','build/**','!build/keep.txt','/secret.txt','logs/','docs/[a-z].md']
paths=['a/b.pyc','build/data','build/keep.txt','secret.txt','sub/secret.txt','logs/a.log','docs/z.md','a.py']
for cls in [pathspec.PathSpec,pathspec.GitIgnoreSpec]:
    p=cls.from_lines('gitwildmatch',rules)
    print(list(p.match_files(paths)))
    print(p.match_file('build/main'),p.match_file('src/name.py'))
