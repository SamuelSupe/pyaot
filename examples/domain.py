# /// script
# requires-python = ">=3.10"
# dependencies = ["idna>=3.10,<4"]
# ///
"""Print the ASCII form of each supplied domain name."""

import sys
import idna


for domain in sys.argv[1:]:
    print(idna.encode(domain).decode("ascii"))
