import math
from typing import Annotated

import fairyflow as ff
from fairyflow import Rect, Text


@ff.function
def wave(phase, n):
    return math.sin(phase * n) * 100


@ff.component
def stack(c, items: list[str] = ["one", "two"], gap: Annotated[float, ff.range(0, 80)] = 10.0):
    y = 0
    for i, item in enumerate(items):
        c.add(Rect(w=c.w, h=40, fill="#3f424d", name=f"cell{i}"), at=(0, y))
        c.add(Text(item, name=f"label{i}"), at=(12, y + 4))
        y += 40 + gap
