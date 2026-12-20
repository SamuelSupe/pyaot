def title():
    from importlib.resources import files
    return files().joinpath('locale','zh.txt').read_text(encoding='utf-8').strip()
