import engines
from .common import render

engines.attempts += 1
if engines.attempts == 1:
    raise RuntimeError("temporarily unavailable")

def transform(text):
    return render(text[::-1])
