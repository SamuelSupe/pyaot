from importlib.resources import files


def initials(text):
    return "".join(word[0].upper() for word in text.split())


def shout(text):
    suffix = files("text_filters").joinpath("suffix.txt").read_text(encoding="utf-8")
    return text.upper() + suffix.strip()


def slug(text):
    try:
        from slugify import slugify
    except ModuleNotFoundError as error:
        if error.name != "slugify":
            raise
        raise SystemExit("rebuild with the slug extra and its wheels") from None
    return slugify(text)
