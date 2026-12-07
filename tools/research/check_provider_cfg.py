#!/usr/bin/env python3
import json
import sys

p = sys.argv[1]
d = json.load(open(p, encoding="utf-8"))
print("base:", d.get("base_url"))
print("model:", d.get("model"))
print("path:", d.get("path"))
k = d.get("api_key", "")
print("key_len:", len(k))
print("placeholder:", any(x in k for x in ("PASTE", "在此粘贴")))
