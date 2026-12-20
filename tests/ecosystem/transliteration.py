from text_unidecode import unidecode
from slugify import slugify
for text in ['Héllo, world!', '北方的河', 'Привет мир','kosten €5', 'Rock & Roll', '影師嗎']:
    print(unidecode(text),slugify(text),slugify(text,allow_unicode=True))
