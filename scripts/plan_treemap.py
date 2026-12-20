#!/usr/bin/env python3
"""Render the implementation plan's AI-time estimates as an SVG treemap.

Usage: python3 scripts/plan_treemap.py [--plan PATH] [--output PATH]
The plan's task list, checkboxes, and CC estimates are the source of truth.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from html import escape
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_PLAN = ROOT / "docs/designs/warp-sim.md"
DEFAULT_OUTPUT = ROOT / ".context/development-treemap.svg"
TASK = re.compile(
    r"^- \[([ x])\] \*\*T(\d+) \([^\n]*?CC: ~([\d.]+) (min|h)\)\*\*"
    r" — ([^—\n]+) — [^\n]+$",
    re.MULTILINE,
)
NAMES = {
    1: "Workspace", 2: "Schwarzschild metric", 3: "Geodesic + oracle",
    4: "GPU renderer", 5: "Validation diff", 6: "Scene schema",
    7: "CLI renderer", 8: "Live web canvas", 9: "CI + release",
    10: "Black-hole explainer", 11: "Review docs", 12: "Toolchain",
    13: "Metric compiler spike", 14: "Fly-around demo", 15: "Accretion disk",
    16: "Spinning black hole", 17: "Warp bubble", 18: "Wormhole",
    19: "Demo gallery",
}
DONE_COLORS = [
    "#245c74", "#366999", "#416481", "#245b91", "#497385", "#37626e",
    "#2e7482", "#475d91", "#516d86", "#49758c", "#557081",
]
TODO_COLORS = [
    "#d86a42", "#c95653", "#ab596c", "#b47439", "#9e604b", "#c05a3c",
    "#a84f60", "#ad7048", "#a96742", "#ae5c55",
]


@dataclass(frozen=True)
class Task:
    number: int
    minutes: int
    done: bool
    area: str

    @property
    def name(self) -> str:
        return NAMES.get(self.number, self.area.strip())


def read_tasks(path: Path) -> list[Task]:
    source = path.read_text(encoding="utf-8")
    section = source.split("## Implementation Tasks\n", 1)
    if len(section) != 2:
        raise ValueError(f"No Implementation Tasks section in {path}")
    body = section[1].split("\n### ", 1)[0]
    task_lines = re.findall(r"^- \[[ x]\] \*\*T\d+", body, re.MULTILINE)
    tasks = []
    for match in TASK.finditer(body):
        state, number, amount, unit, area = match.groups()
        # At least a minute: a task of no area would divide by zero below.
        minutes = max(1, round(float(amount) * (60 if unit == "h" else 1)))
        tasks.append(Task(int(number), minutes, state == "x", area))
    if not tasks or len(tasks) != len(task_lines) or len({task.number for task in tasks}) != len(tasks):
        raise ValueError("Task lines must have unique numbers and a parseable CC estimate")
    return tasks


def squarify(tasks: list[Task], x: float, y: float, width: float, height: float):
    """Yield (task, x, y, width, height), with area proportional to minutes."""
    tasks = sorted(tasks, key=lambda task: task.minutes, reverse=True)
    if not tasks:
        return
    scale = width * height / sum(task.minutes for task in tasks)
    # The algorithm works on areas, not minutes; a fractional final tile is fine.
    while tasks:
        short_side = min(width, height)
        row = [tasks.pop(0)]
        def score(items):
            areas = [task.minutes * scale for task in items]
            total = sum(areas)
            return max(short_side * short_side * max(areas) / (total * total),
                       total * total / (short_side * short_side * min(areas)))
        while tasks and score(row + [tasks[0]]) <= score(row):
            row.append(tasks.pop(0))
        row_area = sum(task.minutes * scale for task in row)
        if width >= height:
            strip = row_area / height
            cursor = y
            for task in row:
                tile_height = task.minutes * scale / strip
                yield task, x, cursor, strip, tile_height
                cursor += tile_height
            x += strip
            width -= strip
        else:
            strip = row_area / width
            cursor = x
            for task in row:
                tile_width = task.minutes * scale / strip
                yield task, cursor, y, tile_width, strip
                cursor += tile_width
            y += strip
            height -= strip


def color_of(task: Task) -> str:
    """The task's colour: blue when done, orange while remaining, by number."""
    colors = DONE_COLORS if task.done else TODO_COLORS
    return colors[(task.number - 1) % len(colors)]


def time_label(minutes: int) -> str:
    return f"{minutes // 60}h {minutes % 60:02d}m" if minutes >= 60 else f"{minutes}m"


def render(tasks: list[Task], source: Path) -> str:
    total = sum(task.minutes for task in tasks)
    done = [task for task in tasks if task.done]
    todo = [task for task in tasks if not task.done]
    done_minutes = sum(task.minutes for task in done)
    todo_minutes = total - done_minutes
    x, y, width, height = 58, 190, 1484, 710
    done_width = width * done_minutes / total
    key_rows = (len(tasks) + 1) // 2
    note_y = max(1192, 982 + (key_rows - 1) * 20 + 30)
    svg_height = note_y + 18
    done_heading = (f'<text x="58" y="162" font-size="24" font-weight="700">Completed · {time_label(done_minutes)}</text>'
                    if done else "")
    todo_heading = (f'<text x="{x + done_width + (14 if done else 0):.1f}" y="162" font-size="24" font-weight="700">Remaining · {time_label(todo_minutes)}</text>'
                    if todo else "")
    pieces = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="{svg_height}" viewBox="0 0 1600 {svg_height}" role="img" aria-labelledby="title desc">
<title id="title">Implementation tasks by estimated AI working time</title>
<desc id="desc">{len(tasks)} tasks total {time_label(total)}; {len(done)} completed {time_label(done_minutes)}; {len(todo)} remaining {time_label(todo_minutes)}. Rectangle area is proportional to estimated AI time.</desc>
<rect width="1600" height="{svg_height}" fill="#111826"/>
<style>
  text {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif; fill: #f8fafc; }}
  .sub {{ fill: #aab8c9; }} .tile {{ stroke: #111826; stroke-width: 3; }}
  .small {{ fill: #c0cad7; }}
</style>
<text x="58" y="64" font-size="37" font-weight="700">Development plan · AI working time</text>
<text x="58" y="105" font-size="19" class="sub">Implementation tasks T{min(t.number for t in tasks)}–T{max(t.number for t in tasks)} · area = estimated AI time · human time excluded</text>
{done_heading}
{todo_heading}
<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="none" stroke="#e7edf6" stroke-width="3"/>
''']
    for group, group_x, group_width in (
        (done, x, done_width),
        (todo, x + done_width, width - done_width),
    ):
        for task, tx, ty, tw, th in squarify(group, group_x, y, group_width, height):
            color = color_of(task)
            caption = f"T{task.number} {task.name} — {time_label(task.minutes)} — {'completed' if task.done else 'remaining'}"
            pieces.append(f'<g><title>{escape(caption)}</title><rect class="tile" x="{tx:.2f}" y="{ty:.2f}" width="{tw:.2f}" height="{th:.2f}" fill="{color}"/>')
            pad = 13
            label_size = 25 if tw >= 120 and th >= 80 else 19
            pieces.append(f'<text x="{tx + pad:.2f}" y="{ty + pad + label_size:.2f}" font-size="{label_size}" font-weight="700">T{task.number}{" ✓" if task.done and tw >= 80 else ""}</text>')
            if tw >= 155 and th >= 95:
                pieces.append(f'<text x="{tx + pad:.2f}" y="{ty + pad + label_size + 29:.2f}" font-size="17">{escape(task.name)}</text>')
                time_y = ty + pad + label_size + 55
            else:
                time_y = ty + pad + label_size + 25
            if th >= time_y - ty + 5 and tw >= 58:
                pieces.append(f'<text x="{tx + pad:.2f}" y="{time_y:.2f}" font-size="17" fill="#e4e9ef">{time_label(task.minutes)}</text>')
            pieces.append('</g>')
    divider = (f'<line x1="{x + done_width:.2f}" y1="{y}" x2="{x + done_width:.2f}" y2="{y + height}" stroke="#fff" stroke-width="4"/>'
               if done and todo else "")
    pieces.append(f'''{divider}
<text x="58" y="952" font-size="22" font-weight="700">Task key</text>
<text x="1440" y="952" text-anchor="end" font-size="17" class="sub">Total {time_label(total)}</text>
''')
    ordered = sorted(tasks, key=lambda task: task.number)
    for i, task in enumerate(ordered):
        col = i // key_rows
        row = i % key_rows
        lx = 58 + col * 750
        ly = 982 + row * 20
        color = color_of(task)
        pieces.append(f'<rect x="{lx}" y="{ly - 11}" width="11" height="11" fill="{color}"/>')
        pieces.append(f'<text x="{lx + 20}" y="{ly}" font-size="15"><tspan font-weight="700">T{task.number}</tspan>  {escape(task.name)}  ·  {time_label(task.minutes)}{"  ✓" if task.done else ""}</text>')
    pieces.append(f'<text x="58" y="{note_y}" font-size="14" class="small">Source: {escape(str(source.relative_to(ROOT)) if source.is_relative_to(ROOT) else str(source))} · Estimates are approximate · Re-run scripts/plan_treemap.py after plan changes.</text>')
    pieces.append('</svg>')
    return "\n".join(pieces) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", type=Path, default=DEFAULT_PLAN)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args()
    tasks = read_tasks(args.plan)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(render(tasks, args.plan), encoding="utf-8")
    print(f"{args.output}: {len(tasks)} tasks, {time_label(sum(t.minutes for t in tasks))} total, "
          f"{time_label(sum(t.minutes for t in tasks if not t.done))} remaining")


if __name__ == "__main__":
    main()
