import semantic_version as sv
print(sv.__version__)
for text in ['1.2.0','1.0.3+custom','1.0.0-rc.1']:
    v=sv.Version(text)
    print(v,v.next_major(),v.next_minor(),v.next_patch())
s=sv.NpmSpec('^1.0 || >=2.1.2 <2.4')
print([str(v) for v in s.filter(map(sv.Version,['0.1.2','1.2.3','2.2.5','3.0.0']))])
