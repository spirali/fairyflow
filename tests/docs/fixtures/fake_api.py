"""A tiny stand-in for the console API, for reference generation tests."""


def _cue_function(ctx):
    def cue(name=None) -> None:
        """Adds a cue at the playhead."""

    return cue


class Element:
    """An element."""

    def move(self, dx: float, dy: float) -> None:
        """Moves the element by dx, dy."""

    def undocumented(self):
        pass

    @property
    def x(self) -> float:
        """Left edge."""
        return 0

    @x.setter
    def x(self, value) -> None:
        pass

    @property
    def id(self) -> str:
        """The element's ID."""
        return ""

    def _private(self):
        pass


class Scene:
    def Rect(self, x=0, y=0, w=200, h=100, name=None):
        """Creates a rectangle."""
