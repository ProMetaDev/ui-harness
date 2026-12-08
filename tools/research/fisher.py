#!/usr/bin/env python3
from math import comb

def fisher_less(k1, n1, k2, n2):
    total = k1 + k2
    denom = comb(n1 + n2, total)
    return sum(comb(n1, k) * comb(n2, total - k) for k in range(k1 + 1)) / denom

print("strict 100/120 vs 115/120: p =", fisher_less(100, 120, 115, 120))
print("taskVerify 114/120 vs 119/120: p =", fisher_less(114, 120, 119, 120))
