#!/usr/bin/env python3
import re
import sys

html = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"<script>(.*?)</script>", html, re.S)
if not m:
    raise SystemExit("no script")
open(sys.argv[2], "w", encoding="utf-8").write(m.group(1))
print("wrote", sys.argv[2], len(m.group(1)))
