"""Helpers for the documentation's prologue examples."""

from fairyflow import Text


def callout(text, target, gap=20):
    """Adds a yellow label to the right of `target` that follows it when it moves."""
    label = Text(text, size=36, color="#d99a06")
    label.left = target.ref.right + gap
    label.center_y = target.ref.center_y
    return label
