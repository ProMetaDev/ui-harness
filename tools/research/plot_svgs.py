#!/usr/bin/env python3
"""Generate dependency-free SVG figures for the paper."""
import csv
from collections import Counter
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
FIG = Path("/mnt/x/dsh_ws/ui-research/research/figures")
FIG.mkdir(parents=True, exist_ok=True)
runs = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))


def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def svg(path, title, subtitle, labels, series, colors, ymax=40):
    W, H = 980, 460
    left, top, bottom = 120, 80, 70
    plot_w, plot_h = W - left - 40, H - top - bottom
    bar_w = plot_w / max(1, len(labels))
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
             f'viewBox="0 0 {W} {H}" font-family="system-ui, sans-serif">']
    parts.append(f'<rect width="{W}" height="{H}" fill="#ffffff"/>')
    parts.append(f'<text x="{left}" y="32" font-size="20" font-weight="600" fill="#17202a">{esc(title)}</text>')
    parts.append(f'<text x="{left}" y="54" font-size="13" fill="#68737d">{esc(subtitle)}</text>')
    # y grid
    for i in range(0, 5):
        y = top + plot_h - plot_h * i / 4
        val = ymax * i / 4
        parts.append(f'<line x1="{left}" y1="{y:.1f}" x2="{W-40}" y2="{y:.1f}" stroke="#e6e9ec"/>')
        parts.append(f'<text x="{left-10}" y="{y+4:.1f}" text-anchor="end" font-size="11" fill="#68737d">{val:.0f}</text>')
    # bars (grouped)
    nseries = len(series)
    inner = bar_w * 0.72
    sub = inner / nseries
    for i, label in enumerate(labels):
        x0 = left + i * bar_w + (bar_w - inner) / 2
        for j, (name, values) in enumerate(series.items()):
            v = values[i]
            h = plot_h * (v / ymax)
            x = x0 + j * sub
            y = top + plot_h - h
            parts.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{sub*0.88:.1f}" height="{h:.1f}" fill="{colors[j]}" rx="2"/>')
            parts.append(f'<text x="{x+sub*0.44:.1f}" y="{y-5:.1f}" text-anchor="middle" font-size="11" fill="#17202a">{v}</text>')
        parts.append(f'<text x="{left+i*bar_w+bar_w/2:.1f}" y="{H-38}" text-anchor="middle" font-size="11" fill="#17202a">{esc(label)}</text>')
    # legend
    lx = left
    for j, name in enumerate(series):
        parts.append(f'<rect x="{lx}" y="{H-18}" width="12" height="12" fill="{colors[j]}" rx="2"/>')
        parts.append(f'<text x="{lx+18}" y="{H-8}" font-size="12" fill="#17202a">{esc(name)}</text>')
        lx += 24 + 8 * len(name)
    parts.append("</svg>")
    Path(path).write_text("\n".join(parts) + "\n", encoding="utf-8")


def counts(dataset):
    rs = [r for r in runs if r["dataset"] == dataset]
    return {
        "success": sum(r["status"] == "success" for r in rs),
        "budget": sum(r["reason"] in ("step_budget", "budget") for r in rs),
        "model_error": sum(r["reason"] == "model_error" for r in rs),
        "other_fail": sum(r["status"] != "success" and r["reason"] not in ("step_budget", "budget", "model_error") for r in rs),
    }


labels = ["qwen", "DeepSeek r2b", "final-38", "final2-37", "final3-40"]
ds = ["qwen-r2-40", "deepseek-r2b-40", "deepseek-final-full-38",
      "deepseek-final-full2-37", "deepseek-final-full3-40"]
cc = [counts(d) for d in ds]
series = {
    "success": [c["success"] for c in cc],
    "budget": [c["budget"] for c in cc],
    "model_error": [c["model_error"] for c in cc],
    "other failure": [c["other_fail"] for c in cc],
}
svg(FIG / "fig1-runs.svg", "Task outcomes by run",
    "40 modify tasks per run; categories overlap when a failed run is also budget/model-error",
    labels, series, ["#2e7d4f", "#b26a00", "#b3261e", "#68737d"], 40)

svg(FIG / "fig2-stability.svg", "Task-level stability across three final runs",
    "35 stable pass, 5 flipped, 0 stable fail",
    ["stable pass", "flipped", "stable fail"],
    {"tasks": [35, 5, 0]}, ["#2e7d4f", "#b26a00", "#b3261e"], 40)

rep_labels = ["express-m04", "requests-m01", "ripgrep-m01", "serde-m02", "serde-m04"]
succ = [3, 3, 3, 1, 3]
tv = [3, 3, 3, 3, 3]
svg(FIG / "fig3-repeats.svg", "Flipped-task repeats",
    "express/requests 5 runs; others 3 runs",
    rep_labels,
    {"success": succ, "taskVerify": tv},
    ["#2e7d4f", "#7aa7ff"], 5)
print("wrote", FIG / "fig1-runs.svg", FIG / "fig2-stability.svg", FIG / "fig3-repeats.svg")
