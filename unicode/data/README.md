# Unicode 17.0.0

These are the unchanged text files in the [Unicode Character Database](https://www.unicode.org/Public/17.0.0/ucd/), stored with `gzip -n9`. See [Unicode License v3](LICENSE.txt). `SHA256SUMS` covers the original uncompressed bytes and the license. The Rust build script reads only local files.

| Upstream directory relative to ucd/ | Files |
| --- | --- |
| auxiliary | GraphemeBreakProperty.txt, GraphemeBreakTest.txt |
| emoji | emoji-data.txt |
| extracted | DerivedNumericValues.txt, DerivedBidiClass.txt |
| root | Blocks.txt, CaseFolding.txt, DerivedCoreProperties.txt, DerivedNormalizationProps.txt, EastAsianWidth.txt, NameAliases.txt, NamedSequences.txt, NormalizationTest.txt, SpecialCasing.txt, UnicodeData.txt |

The two conformance files are used only in tests. Text segmentation follows [UAX #29 revision 47](https://www.unicode.org/reports/tr29/tr29-47.html). Normalization follows [UAX #15 revision 57](https://www.unicode.org/reports/tr15/tr15-57.html). No Python tools or interpreter-generated tables are used.

