#!/usr/bin/env python3
"""Empties the generated blocks of files, in place, for tools/merge-main.sh.

    blank_generated.py FILE...

What is between "<!-- generated: KIND SELECTOR -->" and "<!-- end generated -->" is written again by `cargo xtask gen`
after a merge. If main and a branch each changed a count, the lines that hold it conflict although nothing written by a
person differs, and a merge that keeps the lines of both sides has the paragraph twice: once more at every merge.
With the blocks empty in the three versions, those lines are the same and there is nothing to solve.
"""

import re
import sys
from pathlib import Path

BLOCK = re.compile(r"(<!-- generated: (?:(?!-->).)*-->)(?:(?!<!-- generated: ).)*?(<!-- end generated -->)", re.DOTALL)


def blank(text: str) -> str:
    return BLOCK.sub(r"\1\2", text)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        path = Path(name)
        path.write_bytes(blank(path.read_bytes().decode("utf-8")).encode("utf-8"))
