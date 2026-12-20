from iniconfig import IniConfig, ParseError
cfg=IniConfig('settings.ini',data='[tool]\nname = 示例\nlines = first\n    second\nworkers = 8\n[io]\nactive = yes\n')
print(list(cfg.sections),list(cfg['tool'].items()))
print(cfg.get('tool','workers',int),cfg.lineof('io','active'))
try: IniConfig('settings.ini',data='[tool]\nx=1\nx=2\n')
except ParseError as e: print(e.lineno,e.msg)
