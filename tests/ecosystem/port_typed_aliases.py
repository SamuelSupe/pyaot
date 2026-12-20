import annotationlib
import typing
import typing_extensions as te


class Document(te.TypedDict):
    key: str
    tags: te.NotRequired[list[str]]


def is_text(value: object) -> te.TypeIs[str]:
    return isinstance(value, str)


print(te.get_annotations is annotationlib.get_annotations,
      te.evaluate_forward_ref is typing.evaluate_forward_ref,
      te.Format is annotationlib.Format)
print(sorted(Document.__required_keys__), sorted(Document.__optional_keys__))
print(te.get_annotations(is_text, format=te.Format.STRING))
print(te.get_type_hints(is_text)['return'] == te.TypeIs[str], is_text(42))
print(te.evaluate_forward_ref(te.ForwardRef('Document'), globals=globals()) is Document)
print(te.get_annotations(Document, format=te.Format.VALUE)['key'] is str)
