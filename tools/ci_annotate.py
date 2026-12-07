"""Turn the failing lines of a check log into a GitHub Actions error annotation.

Full job logs need a signed-in GitHub account; annotations are readable by anyone on a public repository.
    python tools/ci_annotate.py check.log
"""

import re
import sys

BAD = re.compile(r"^error|^\s*error[:\[]|panicked|FAIL|failed|Diff in|Traceback|Error:")


def main(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    picked = []
    for i, line in enumerate(lines):
        if BAD.search(line):
            picked.extend(lines[i : i + 6])
        if len(picked) >= 48:
            break
    text = "\n".join(picked + ["--- end of log ---"] + lines[-15:])[:3800]
    text = text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    print("::error::" + text)


if __name__ == "__main__":
    main(sys.argv[1])
