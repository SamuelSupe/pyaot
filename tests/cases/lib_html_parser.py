from html.parser import HTMLParser
import mimetypes
class TagCollector(HTMLParser):
    def handle_starttag(self, tag, attrs):print('<',tag,attrs)
    def handle_endtag(self, tag):print('>',tag)
    def handle_data(self, data):print('data',data)
    def handle_comment(self,data):print('comment',data)
doc=TagCollector()
for part in ['<DiV id="abc" disab','led>hell&#111; &am','p; 中文<br/>', '<!--hi--></div>']:doc.feed(part)
doc.close()
print(mimetypes.guess_file_type('archive.tar.gz'))
print(mimetypes.guess_type('hello.html'),mimetypes.guess_extension('text/plain'))

