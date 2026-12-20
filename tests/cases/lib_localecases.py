import locale
locale.setlocale(locale.LC_ALL, "C")
print(locale.format_string("%d %s %.2f", (123456, "π", 2.25), grouping=True))
print(locale.normalize("en_US.utf8"), locale.strcoll("a", "z") < 0)
original = locale.localeconv()
print(original["decimal_point"], original["grouping"], locale.nl_langinfo(locale.RADIXCHAR))
locale._override_localeconv = dict(decimal_point=",", thousands_sep="·", grouping=[3, 2, 0])
print(locale.format_string("%.2f", 123456789.125, grouping=True))
print(locale.atoi("1·23·456"), locale.atof("2·000,5"))
try: locale.setlocale(locale.LC_NUMERIC, "not_A_locale")
except locale.Error as e: print(type(e).__name__)

