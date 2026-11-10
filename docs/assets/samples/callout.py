"""Helpers for the documentation's prologue examples."""


def callout(text, target, gap=20):
    """Adds a yellow label to the right of `target` that follows it when it moves."""
    label = Text(f"<text color='#f5c542' size='36'>{text}</text>")
    label.left = target.right + (gap, 0)
    return label
