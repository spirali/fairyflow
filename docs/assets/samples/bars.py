"""A small bar chart generator, for the documentation's component examples."""

import fairyflow as ff
from fairyflow import Rect, Text


@ff.component
def bars(c, values: list[float] = [3.0, 5.0, 2.0], color: ff.Color = "#6c5fd0"):
    gap = 24
    width = (c.w - gap * (len(values) - 1)) / len(values)
    top = max(values)
    for i, value in enumerate(values):
        h = (c.h - 60) * value / top
        x = i * (width + gap)
        c.add(Rect(w=width, h=h, fill=color, name=f"bar{i}"), at=(x, c.h - 60 - h))
        c.add(Text(f"{value:g}", size=40, name=f"label{i}"), center=(x + width / 2, c.h - 24))
