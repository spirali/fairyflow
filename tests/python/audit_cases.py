"""The console audit (feature 008, FR-023 to FR-026): wrong arguments for every public member.

`CASES` maps each member, written `Class.name()` for functions, `Class.name=` for settable
properties and `Class.name` for read-only ones, to the calls that must fail. Each call is a
template with `{bad}`, the argument it is about (or `None` for a setter), and the bad values to try.
`NO_ARGUMENTS` lists members that take nothing, so the coverage check knows they were considered.
"""

# Objects every case can use, made once per editor.
SETUP = """
box = Rect(100, 100, 200, 100, name="box")
other = Rect(400, 100, 100, 100, name="other")
words = Text("Hello «who:world»", x=100, y=400)
snippet = Code("fn «f:main»() {}", "rust", x=100, y=600)
line1 = Line(0, 0, 100, 0)
oval = Ellipse(600, 100)
pile = Column(Rect(800, 100, 50, 50), Rect(800, 200, 50, 50), x=0, y=0, align="start")
team = Group(Rect(1000, 100, 50, 50), Rect(1100, 100, 50, 50))
wave = Path([(0, 0), (100, 0), (100, 100)], x=1200, y=600)
pointer = Arrow((100, 900), box.center)
bare = Path([(0, 0), (100, 0), (50, 50)], x=1500, y=900, closed=True, fill="red")
bare.stroke = None
cue("two")
@ff.component
def audit_gen(c, n: float = 1):
    pass
""".strip()

# A snapshot of the whole document, compared before and after each case.
FINGERPRINT = (
    "print(repr([(s, d.element_json(s, e)) for d in [scene._ctx.doc] for s in d.scene_ids() "
    "for e in d.all_element_ids(s)] + [d.segments(s) for d in [scene._ctx.doc] "
    "for s in d.scene_ids()] + [scene._ctx.doc.project_json()]))"
)

NUMBER = ['"abc"', "None", "True", "[1]"]
# A position may be left out (None) for automatic placement.
POSITION = ['"abc"', "True", "[1]"]
POSITIVE = NUMBER + ["-5", "0"]
NON_NEGATIVE = NUMBER + ["-5"]
FRACTION = NUMBER + ["-0.5", "2"]
INTEGER = ['"abc"', "None", "True", "1.5"]
COLOR = ["42", '"notacolor"']
OPTIONAL_COLOR = COLOR
POINT = ['"ab"', "(1,)", '(1, "a")', "None", "42"]
POINT_ONLY = ['"ab"', "(1,)", "None", "42"]
ANCHOR = ["(1, 2)", '"ab"', "None", "42"]
ELEMENT = ["42", '"box"', "None"]
TEXT = ["42", "None"]
OPTIONAL_TEXT = ["42", "[1]"]
BOOLEAN = ['"yes"', "1", "None"]
SEGMENT = ['"nosuchcue"', "99", "1.5", "True"]
STROKE = ['"red"', "(1, 2)", '("red",)', '("red", "wide")', '("red", -1)']
HEAD = ['"arrowish"', "42", '("dot", "big")', '("dot", -1)']
HANDLE = ['"ab"', "(1,)", "42"]
NAME = ["42", '"has space"']
INDEX_NODES = ['"a"', "None", "99", "1.5"]
DRAWINGS = ["2", "None", '"Copy"', '"x"']

CASES: dict[str, list[tuple[str, str | None, list[str]]]] = {
    # ---- constructors ----
    "SceneRef.Rect()": [
        ("Rect(x={bad})", "x", POSITION),
        ("Rect(y={bad})", "y", POSITION),
        ("Rect(w={bad})", "w", POSITIVE + ['"wide"']),
        ("Rect(h={bad})", "h", POSITIVE),
        ("Rect(fill={bad})", "fill", COLOR),
        ("Rect(stroke={bad})", "stroke", COLOR),
        ("Rect(stroke_width={bad})", "stroke_width", ['"abc"', "True", "-5"]),
        ("Rect(corner_radius={bad})", "corner_radius", ['"abc"', "True", "-5"]),
        ("Rect(name={bad})", "name", NAME),
    ],
    "SceneRef.Ellipse()": [
        ("Ellipse(x={bad})", "x", POSITION),
        ("Ellipse(y={bad})", "y", POSITION),
        ("Ellipse(w={bad})", "w", POSITIVE),
        ("Ellipse(h={bad})", "h", POSITIVE),
        ("Ellipse(fill={bad})", "fill", COLOR),
        ("Ellipse(stroke={bad})", "stroke", COLOR),
        ("Ellipse(stroke_width={bad})", "stroke_width", ['"abc"', "True", "-5"]),
        ("Ellipse(name={bad})", "name", NAME),
    ],
    "SceneRef.Line()": [
        ("Line(x={bad})", "x", POSITION),
        ("Line(y={bad})", "y", POSITION),
        ("Line(x2={bad})", "x2", NUMBER),
        ("Line(y2={bad})", "y2", NUMBER),
        ("Line(stroke={bad})", "stroke", COLOR),
        ("Line(stroke_width={bad})", "stroke_width", ['"abc"', "True", "-5", "0"]),
        ("Line(name={bad})", "name", NAME),
    ],
    "SceneRef.Path()": [
        ("Path({bad})", "nodes", ["42", "None", "[(0, 0)]", '[(0, 0), "ab"]']),
        ("Path([(0, 0), (1, 1)], closed={bad})", "closed", BOOLEAN),
        ("Path([(0, 0), (1, 1)], x={bad})", "x", POSITION),
        ("Path([(0, 0), (1, 1)], y={bad})", "y", POSITION),
        ("Path([(0, 0), (1, 1)], fill={bad})", "fill", COLOR),
        ("Path([(0, 0), (1, 1)], stroke={bad})", "stroke", COLOR),
        ("Path([(0, 0), (1, 1)], stroke_width={bad})", "stroke_width", ['"abc"', "True", "-5", "0"]),
        ("Path([(0, 0), (1, 1)], name={bad})", "name", NAME),
    ],
    "SceneRef.Arrow()": [
        ("Arrow({bad}, (1, 1))", "start", POINT_ONLY),
        ("Arrow((0, 0), {bad})", "end", POINT_ONLY),
        ("Arrow((0, 0), (1, 1), start_head={bad})", "start_head", ['"arrowish"', "42"]),
        ("Arrow((0, 0), (1, 1), end_head={bad})", "end_head", ['"arrowish"', "42"]),
        ("Arrow((0, 0), (1, 1), head_size={bad})", "head_size", [v for v in POSITIVE if v != "None"]),
        ("Arrow((0, 0), (1, 1), stroke={bad})", "stroke", COLOR),
        ("Arrow((0, 0), (1, 1), stroke_width={bad})", "stroke_width", ['"abc"', "True", "-5", "0"]),
        ("Arrow((0, 0), (1, 1), curve={bad})", "curve", ['"abc"', "True", "[1]"]),
        ("Arrow((0, 0), (1, 1), name={bad})", "name", NAME),
    ],
    "SceneRef.Text()": [
        ("Text({bad})", "markup", TEXT),
        ('Text("a", x={bad})', "x", POSITION),
        ('Text("a", y={bad})', "y", POSITION),
        ('Text("a", name={bad})', "name", NAME),
    ],
    "SceneRef.Math()": [
        ("Math({bad})", "source", TEXT),
        ('Math("a", x={bad})', "x", POSITION),
        ('Math("a", y={bad})', "y", POSITION),
        ('Math("a", name={bad})', "name", NAME),
        ('Math("a", style={bad})', "style", OPTIONAL_TEXT),
    ],
    "SceneRef.Code()": [
        ("Code({bad})", "source", TEXT),
        ('Code("a", language={bad})', "language", TEXT),
        ('Code("a", x={bad})', "x", POSITION),
        ('Code("a", y={bad})', "y", POSITION),
        ('Code("a", theme={bad})', "theme", OPTIONAL_TEXT),
        ('Code("a", font={bad})', "font", OPTIONAL_TEXT),
        ('Code("a", size={bad})', "size", ['"abc"', "True", "-5", "0"]),
        ('Code("a", name={bad})', "name", NAME),
    ],
    "SceneRef.Image()": [
        ("Image({bad})", "path", TEXT),
        ('Image("a.png", x={bad})', "x", POSITION),
        ('Image("a.png", y={bad})', "y", POSITION),
        ('Image("a.png", w={bad})', "w", ['"abc"', "True", "-5", "0"]),
        ('Image("a.png", h={bad})', "h", ['"abc"', "True", "-5", "0"]),
        ('Image("a.png", name={bad})', "name", NAME),
    ],
    "SceneRef.Drawing()": [
        ("Drawing(name={bad})", "name", NAME),
        ("Drawing(w={bad})", "w", POSITIVE),
        ("Drawing(h={bad})", "h", POSITIVE),
        ("Drawing(x={bad})", "x", ['"abc"', "True"]),
        ("Drawing(y={bad})", "y", ['"abc"', "True"]),
        ("Drawing(open={bad})", "open", BOOLEAN),
    ],
    "SceneRef.Group()": [
        ("Group({bad})", "elements", ELEMENT),
        ("Group(other, name={bad})", "name", NAME),
        ("Group(direction={bad})", "direction", ['"up"', "42"]),
        ("Group(align={bad})", "align", ['"middle"', "(1, 2, 3)", '"x"']),
        ("Group(gap={bad})", "gap", NON_NEGATIVE),
        ("Group(reserve={bad})", "reserve", BOOLEAN),
        ("Group(padding={bad})", "padding", NON_NEGATIVE),
        ("Group(x={bad}, y=0)", "x", POSITION),
        ("Group(x=0, y={bad})", "y", POSITION),
        ("Group(x={bad})", "y", ["5"]),
    ],
    "SceneRef.Component()": [
        ("Component({bad})", "generator", ["42", "None", '"nosuch"']),
        ("Component(audit_gen, x={bad}, y=0)", "x", POSITION),
        ("Component(audit_gen, w={bad})", "w", POSITIVE),
        ("Component(audit_gen, h={bad})", "h", POSITIVE),
        ("Component(audit_gen, name={bad})", "name", NAME),
        ("Component(audit_gen, n={bad})", "n", ['"abc"', "None", "True", "[1]"]),
    ],
    "SceneRef.Row()": [
        ("Row({bad})", "elements", ELEMENT),
        ("Row(align={bad})", "align", ['"middle"', "[1]"]),
        ("Row(gap={bad})", "gap", NON_NEGATIVE),
        ("Row(name={bad})", "name", NAME),
    ],
    "SceneRef.Column()": [
        ("Column({bad})", "elements", ELEMENT),
        ("Column(align={bad})", "align", ['"middle"', "[1]"]),
        ("Column(gap={bad})", "gap", NON_NEGATIVE),
        ("Column(y={bad})", "x", ["5"]),
    ],
    "Node()": [
        ("Node({bad}, 0)", "x", NUMBER),
        ("Node(0, {bad})", "y", NUMBER),
        ("Node(0, 0, in_={bad})", "in_", HANDLE),
        ("Node(0, 0, out={bad})", "out", HANDLE),
        ("Node(0, 0, smooth={bad})", "smooth", BOOLEAN),
    ],
    # ---- the scene ----
    "SceneRef.grid()": [
        ("grid({bad}, 2, 2)", "source", ELEMENT),
        ("grid(other, {bad}, 2)", "cols", INTEGER + ["0"]),
        ("grid(other, 2, {bad})", "rows", INTEGER + ["0"]),
        ("grid(other, 2, 2, gap={bad})", "gap", ['"abc"', "True", "-5", "(1,)", "(-1, 2)"]),
        ("grid(other, 2, 2, at={bad})", "at", ['"ab"', "(1,)", '(1, "a")', "42"]),
        ("grid(other, 2, 2, cell={bad})", "cell", ['"ab"', "(1,)", "(0, 5)", "42"]),
        ("grid(other, 2, 2, order={bad})", "order", ['"diagonal"', "42"]),
        ("grid(other, 2, 2, by={bad})", "by", ['"size"', "42"]),
        ("grid(other, 2, 2, group={bad})", "group", NAME),
    ],
    "SceneRef.find()": [
        ("scene.find({bad})", "predicate", ["42", "None"]),
        ("scene.find(lambda e: True, deep={bad})", "deep", BOOLEAN),
    ],
    "SceneRef.pick()": [("scene.pick({bad})", "names", ["42", "None"])],
    "SceneRef.duplicate()": [
        ("scene.duplicate(name={bad})", "name", ["42"]),
        ("scene.duplicate(history={bad})", "history", BOOLEAN),
    ],
    "SceneRef.move_to()": [("scene.move_to({bad})", "index", INTEGER + ["99"])],
    "SceneRef.name=": [("scene.name = {bad}", None, ["42", "None", '"has space"'])],
    "SceneRef.background=": [("scene.background = {bad}", None, OPTIONAL_COLOR)],
    # ---- elements ----
    "Element.add()": [
        ("pile.add({bad})", "element", ELEMENT),
        ("pile.add(other, index={bad})", "index", ['"abc"', "True", "1.5", "99"]),
    ],
    "Element.add_item()": [
        # pile holds rectangles, so even good text is refused for it.
        ("pile.add_item({bad})", "text", ["42", "[1]", '"abc"']),
    ],
    "Element.remove()": [
        ("pile.remove({bad})", "element", ELEMENT + ["box"]),
    ],
    "Element.move_child()": [
        ("pile.move_child({bad}, 0)", "element", ELEMENT),
        ("pile.move_child(pile.children[0], {bad})", "index", INTEGER + ["99"]),
    ],
    "Element.duplicate()": [("box.duplicate(drawings={bad})", "drawings", DRAWINGS)],
    "Collection.duplicate()": [("scene.pick('box').duplicate(drawings={bad})", "drawings", DRAWINGS)],
    "Element.copy_to()": [
        ("box.copy_to({bad})", "scene", ["None", '"intro"', "42", "box"]),
        ("box.copy_to(scene, parent={bad})", "parent", ["42", "box", "pile.children[0]"]),
        ("box.copy_to(scene, drawings={bad})", "drawings", DRAWINGS),
    ],
    "Collection.copy_to()": [
        ("scene.pick('box').copy_to({bad})", "scene", ["None", '"intro"', "42", "box"]),
        ("scene.pick('box').copy_to(scene, parent={bad})", "parent", ["42", "box", "pile.children[0]"]),
        ("scene.pick('box').copy_to(scene, drawings={bad})", "drawings", DRAWINGS),
    ],
    "Element.index=": [("box.index = {bad}", None, ['"a"', "None", "-1", "99", "1.5", "True"])],
    "SceneRef.add()": [
        ("scene.add({bad})", "element", ELEMENT),
        ("scene.add(box, index={bad})", "index", ['"abc"', "True", "1.5", "99"]),
    ],
    "paste()": [("paste(drawings={bad})", "drawings", DRAWINGS)],
    "Element.arrow_to()": [('snippet.arrow_to({bad})', "tag", ["42", "None"])],
    "Element.born=": [("box.born = {bad}", None, SEGMENT)],
    "Element.dies=": [("box.dies = {bad}", None, SEGMENT)],
    "Element.born_here()": [
        ("box.born_here(fade={bad})", "fade", ['"abc"', "True", "-1"]),
        ("box.born_here(wipe={bad})", "wipe", ['"diagonal"', '("right", -1)', "42"]),
    ],
    "Element.center_on_slide()": [("box.center_on_slide(keep={bad})", "keep", BOOLEAN)],
    "Element.align_to()": [
        ("box.align_to(x={bad})", "x", ['"abc"', "True", "[1]"]),
        ("box.align_to(y={bad})", "y", ['"abc"', "True", "[1]"]),
        ("box.align_to(x=0.5, to={bad})", "to", ["42", '"box"', "(1, 2)"]),
        ("pile.children[0].align_to(y={bad})", "y", ["1", "0.5"]),
    ],
    "Element.clear_key()": [
        ("box.clear_key({bad})", "name", ["42", '"nosuch"']),
        ('box.clear_key("x", at={bad})', "at", ['"abc"', "True", "-1"]),
        ('box.clear_key("x", segment={bad})', "segment", SEGMENT[:1] + ["99"]),
    ],
    "Element.closed=": [("wave.closed = {bad}", None, BOOLEAN), ("pointer.closed = {bad}", None, ["True"])],
    "Element.corner_radius=": [("box.corner_radius = {bad}", None, NON_NEGATIVE)],
    "Element.delete_node()": [("wave.delete_node({bad})", "i", INDEX_NODES)],
    "Element.insert_node()": [
        ("wave.insert_node({bad})", "segment", INDEX_NODES),
        ("wave.insert_node(0, t={bad})", "t", FRACTION),
    ],
    "Element.direction=": [("pile.direction = {bad}", None, ['"up"', "42"])],
    "Element.align=": [("pile.align = {bad}", None, ['"middle"', "(1, 2, 3)", "None"])],
    "Element.gap=": [("pile.gap = {bad}", None, NON_NEGATIVE)],
    "Element.reserve=": [("pile.reserve = {bad}", None, BOOLEAN)],
    # `None` unpins an end (feature 012), so it is a valid value here.
    # Feature 012: every path takes these, whatever made it; heads need a stroke, a closed path has
    # no start or end, a free path has no end gap, and a pinned path cannot be closed.
    "Element.end=": [
        ("pointer.end = {bad}", None, ['"ab"', "(1,)", "42"]),
        ("wave.end = {bad}", None, ['"ab"', "(1,)", "42"]),
        ("bare.end = {bad}", None, ["(1, 2)"]),
    ],
    "Element.start=": [
        ("pointer.start = {bad}", None, POINT_ONLY),
        ("line1.start = {bad}", None, POINT_ONLY),
        ("bare.start = {bad}", None, ["(1, 2)"]),
    ],
    "Element.end_head=": [
        ("pointer.end_head = {bad}", None, HEAD),
        ("line1.end_head = {bad}", None, HEAD),
        ("bare.end_head = {bad}", None, ['"triangle"']),
    ],
    "Element.start_head=": [
        ("pointer.start_head = {bad}", None, HEAD),
        ("wave.start_head = {bad}", None, HEAD),
        ("bare.start_head = {bad}", None, ['"dot"']),
    ],
    # A rectangle takes `None` for no fill (feature 012, FR-022); words is text, which has no fill.
    "Element.fill=": [("box.fill = {bad}", None, COLOR), ("words.fill = {bad}", None, ["None"])],
    "Element.stroke=": [("box.stroke = {bad}", None, STROKE)],
    "Element.stroke_color=": [("box.stroke_color = {bad}", None, COLOR)],
    "Element.stroke_width=": [("box.stroke_width = {bad}", None, ['"abc"', "True", "[1]", "-1"])],
    # Feature 028: styles.
    "Element.style=": [("box.style = {bad}", None, ["42", '"nosuch"', "True"])],
    "Element.inherit()": [("box.inherit({bad})", "members", ["42", '"nosuch"'])],
    "Collection.inherit()": [("scene.pick('box').inherit({bad})", "members", ["42"])],
    "Styles.__getitem__()": [("project.styles[{bad}]", None, ["42", '"nosuch"'])],
    "Styles.new()": [("project.styles.new({bad})", "name", ["42", '"shape"', '"1x"'])],
    "Styles.from_element()": [
        ("project.styles.from_element({bad}, 'fresh')", "element", ["42", '"box"']),
        ("project.styles.from_element(box, {bad})", "name", ["42"]),
    ],
    "Style.base=": [("project.styles.shape.base = {bad}", None, ["42", '"nosuch"'])],
    "Style.rename()": [("project.styles.shape.rename({bad})", "name", ["42"])],
    "Style.update_from()": [
        ("project.styles.shape.update_from({bad})", "element", ["42", '"box"'])
    ],
    **{
        f"Style.{name}=": [(f"project.styles.shape.{name} = {{bad}}", None, bad)]
        for name, bad in {
            "fill": ["42", '"nosuch"'],
            "stroke_color": ["42", '"nosuch"', "None"],
            "stroke_width": ["-1", "True", "None", '"nosuch"'],
            "dash": ["[-1]", "True", '"nosuch"'],
            "dash_offset": ["True", '"nosuch"'],
            "line_cap": ['"x"', "1"],
            "corner_radius": ["-1", "True"],
            "start_head": ['"x"', "1"],
            "start_head_size": ["0", "True"],
            "end_head": ['"x"', "1"],
            "end_head_size": ["0", "True"],
            "font": ["42", '""', "None"],
            "size": ["0", '"nosuch"'],
            "weight": ["0", "1.5", '"x"'],
            "italic": ["1", '"x"'],
            "color": ["42", '"nosuch"'],
            "theme": ['"x"', "1"],
        }.items()
    },
    # Feature 027: `bare` has no stroke to dash; `None` is a solid pattern, so it is accepted.
    "Element.dash=": [
        ("line1.dash = {bad}", None, ['"abc"', "42", "True", "[4, -1]", '["a"]']),
        ("bare.dash = {bad}", None, ["[4, 4]"]),
    ],
    "Element.dash_offset=": [
        ("line1.dash_offset = {bad}", None, NUMBER),
        ("bare.dash_offset = {bad}", None, ["1"]),
    ],
    "Element.line_cap=": [
        ("line1.line_cap = {bad}", None, ['"butt"', "42", "None"]),
        ("bare.line_cap = {bad}", None, ['"round"']),
    ],
    "Element.font=": [("snippet.font = {bad}", None, OPTIONAL_TEXT)],
    "Element.theme=": [("snippet.theme = {bad}", None, OPTIONAL_TEXT)],
    "Element.language=": [("snippet.language = {bad}", None, TEXT)],
    "Element.size=": [("snippet.size = {bad}", None, ['"abc"', "True", "-5", "0"])],
    "Element.weight=": [("words.weight = {bad}", None, ['"heavy"', "True", "0", "1001", "None"])],
    "Element.italic=": [("words.italic = {bad}", None, ['"yes"', "1", "None"])],
    "Element.rich=": [("words.rich = {bad}", None, ['"yes"', "1", "None"])],
    "Element.source=": [("snippet.source = {bad}", None, TEXT)],
    "Element.markup=": [("words.markup = {bad}", None, TEXT)],
    "Element.color=": [("words.color = {bad}", None, OPTIONAL_COLOR)],
    "Element.path=": [("box.path = {bad}", None, ['"a.png"'])],
    "Element.stretch=": [("box.stretch = {bad}", None, ["True"])],
    "Element.w=": [("box.w = {bad}", None, POSITIVE), ("team.w = {bad}", None, ['"abc"', "True", "-5", "0"])],
    "Element.h=": [("box.h = {bad}", None, POSITIVE), ("team.h = {bad}", None, ['"abc"', "True", "-5", "0"])],
    "Element.padding=": [("team.padding = {bad}", None, NON_NEGATIVE), ("box.padding = {bad}", None, ["4"])],
    "Element.x=": [("box.x = {bad}", None, NUMBER)],
    "Element.y=": [("box.y = {bad}", None, NUMBER)],
    "Element.x2=": [("line1.x2 = {bad}", None, NUMBER)],
    "Element.y2=": [("line1.y2 = {bad}", None, NUMBER)],
    "Element.opacity=": [("box.opacity = {bad}", None, FRACTION)],
    "Element.zoom=": [("box.zoom = {bad}", None, POSITIVE)],
    "Element.focus=": [("box.focus = {bad}", None, ['"ab"', "(1,)", '(1, "a")', "42"])],
    "Element.zoom_clip=": [("box.zoom_clip = {bad}", None, ['"ab"', "42"])],
    "Element.zoom_to()": [("box.zoom_to({bad})", "target", ["42", '"nosuch"'])],
    "SceneRef.zoom=": [("scene.zoom = {bad}", None, POSITIVE)],
    "SceneRef.focus=": [("scene.focus = {bad}", None, ['"ab"', "(1,)", '(1, "a")', "42"])],
    "SceneRef.key()": [("scene.key(zoom={bad})", "zoom", POSITIVE)],
    "SceneRef.bind()": [("scene.bind({bad}, 1)", "name", ["42", '"nosuch"'])],
    "SceneRef.keys()": [("scene.keys({bad})", "name", ["42", '"nosuch"'])],
    "SceneRef.zoom_to()": [("scene.zoom_to({bad})", "target", ["42", '"nosuch"'])],
    "SceneRef.shift_keys()": [("scene.shift_keys({bad})", "by", ['"abc"', "None"])],
    "SceneRef.stretch_keys()": [("scene.stretch_keys({bad})", "factor", ['"abc"', "0"])],
    "SceneRef.ease_keys()": [("scene.ease_keys({bad})", "ease", ['"abc"', "42"])],
    "Element.rotation=": [("box.rotation = {bad}", None, NUMBER)],
    "Element.scale=": [("box.scale = {bad}", None, POSITIVE + ['("a", 1)', "(1, 2, 3)"])],
    "Element.pivot=": [("box.pivot = {bad}", None, ['"ab"', "(1,)", '(1, "a")', "42"])],
    "Element.clip=": [("box.clip = {bad}", None, ['"abc"', "(0, 1)", "(0, 0, 0, 2)", "(0, 0, 0, -1)", "True", "2"])],
    "Element.clip_left=": [("box.clip_left = {bad}", None, FRACTION)],
    "Element.clip_top=": [("box.clip_top = {bad}", None, FRACTION)],
    "Element.clip_right=": [("box.clip_right = {bad}", None, FRACTION)],
    "Element.clip_bottom=": [("box.clip_bottom = {bad}", None, FRACTION)],
    "Element.wipe_in=": [("box.wipe_in = {bad}", None, ['"diagonal"', '("right", -1)', "42", '("right",)', '("right", "slow")'])],
    "Element.wipe_out=": [("box.wipe_out = {bad}", None, ['"diagonal"', '("right", -1)', "42", '("right",)', '("right", "slow")'])],
    "Element.reveal()": [
        ("box.reveal(direction={bad})", "direction", ['"diagonal"', "42", "None"]),
        ("box.reveal(duration={bad})", "duration", ['"abc"', "-1", "True"]),
        ("box.reveal(at={bad})", "at", ['"abc"', "-1", "True"]),
        ("box.reveal(ease={bad})", "ease", ['"wobbly"', "42"]),
    ],
    "Element.hide()": [
        ("box.hide(direction={bad})", "direction", ['"diagonal"', "42", "None"]),
        ("box.hide(duration={bad})", "duration", ['"abc"', "-1", "True"]),
        ("box.hide(at={bad})", "at", ['"abc"', "-1", "True"]),
        ("box.hide(ease={bad})", "ease", ['"wobbly"', "42"]),
    ],
    "Element.fade_in=": [("box.fade_in = {bad}", None, ['"abc"', "True", "[1]", "-1"])],
    # box is at the top level, so it has no parent to align in.
    "Element.align_self=": [
        ("pile.children[0].align_self = {bad}", None, ['"abc"', "(1,)", '("a", 1)', "(None, None)"]),
        ("box.align_self = {bad}", None, ["(0, 1)"]),
    ],
    "Element.fade_out=": [("box.fade_out = {bad}", None, ['"abc"', "True", "[1]", "-1"])],
    "Element.name=": [("box.name = {bad}", None, ["42", '"has space"'])],
    "Element.key()": [
        ("box.key(x={bad})", "x", NUMBER),
        ("box.key(opacity={bad})", "opacity", FRACTION),
        ("box.key(fill={bad})", "fill", COLOR),
        ("team.key(w={bad})", "w", ['"abc"', "True", "-5", "0"]),
        ("team.key(align={bad})", "align", ['"middle"', "(1, 2, 3)", "None"]),
        ("box.key(x=1, at={bad})", "at", ['"abc"', "True", "-1"]),
        ("box.key(x=1, ease={bad})", "ease", ['"wobbly"', "42"]),
        ("box.key(x=1, segment={bad})", "segment", ['"nosuchcue"', "99"]),
        ('box.key("x", hold={bad})', "hold", ['"yes"', "1"]),
        ("box.key({bad})", "name", ['"nosuch"', "42"]),
        ("wave.key(shape={bad})", "shape", ['"ab"', "[(0, 0)]", "42"]),
    ],
    "Element.keys()": [("box.keys({bad})", "name", ["42", '"nosuch"'])],
    "SceneRef.insert_time()": [
        ("scene.insert_time({bad})", "seconds", POSITIVE),
        ("scene.insert_time(0.5, at={bad})", "at", ['"abc"', "True", "-1"]),
        ("scene.insert_time(0.5, segment={bad})", "segment", SEGMENT[:1] + ["99"]),
    ],
    "SceneRef.remove_time()": [
        ("scene.remove_time({bad})", "seconds", POSITIVE),
        ("scene.remove_time(0.5, at={bad})", "at", ['"abc"', "True", "-1"]),
        ("scene.remove_time(0.5, segment={bad})", "segment", SEGMENT[:1] + ["99"]),
    ],
    "Element.shift_keys()": [
        ("box.shift_keys({bad})", "by", NUMBER),
        ("box.shift_keys(0.1, {bad})", "name", ["42", '"nosuch"']),
        ("box.shift_keys(0.1, at={bad})", "at", ['"abc"', "True", "-1", "[]", "0.5"]),
        ("box.shift_keys(0.1, segment={bad})", "segment", SEGMENT[:1] + ["99"]),
    ],
    "Element.stretch_keys()": [
        ("box.stretch_keys({bad})", "factor", POSITIVE),
        ("box.stretch_keys(2, about={bad})", "about", ['"abc"', "-5"]),
        ("box.stretch_keys(2, at={bad})", "at", ['"abc"', "-1"]),
    ],
    "Element.ease_keys()": [
        ("box.ease_keys({bad})", "ease", ['"wobbly"', "42", "None"]),
        ('box.ease_keys("linear", {bad})', "name", ["42", '"nosuch"']),
    ],
    "Element.clear_keys()": [
        ("box.clear_keys({bad})", "name", ["42", '"nosuch"']),
        ("box.clear_keys(at={bad})", "at", ['"abc"', "-1"]),
        ("box.clear_keys(segment={bad})", "segment", SEGMENT[:1] + ["99"]),
    ],
    "Element.line()": [("snippet.line({bad})", "number", INTEGER + ["0", "99"])],
    "Element.lines()": [
        ("snippet.lines({bad}, 1)", "first", INTEGER + ["0"]),
        ("snippet.lines(1, {bad})", "last", INTEGER + ["0"]),
    ],
    "Element.tag()": [("snippet.tag({bad})", "name", ["42", "None", '"missing"'])],
    "Element.move()": [
        ("box.move({bad}, 0)", "dx", NUMBER),
        ("box.move(0, {bad})", "dy", NUMBER),
    ],
    "Element.place()": [
        ("box.place({bad}, 0)", "x", NUMBER),
        ("box.place(0, {bad})", "y", NUMBER),
    ],
    # The box points are read from a fraction of the box.
    **{
        f"{cls}.point()": [
            (f"{target}.point({{bad}}, 0)", "fx", NUMBER),
            (f"{target}.point(0, {{bad}})", "fy", NUMBER),
        ]
        for cls, target in (("Element", "box"), ("Part", 'snippet.tag("f")'), ("Slide", "slide"))
    },
    # ---- expressions (feature 017) ----
    "Element.definition()": [("box.definition({bad})", "prop", ['"nosuch"', "42", "None"])],
    "Element.unbind()": [("box.unbind({bad})", "prop", ['"nosuch"', "42", "None"])],
    "expr()": [("expr({bad})", "text", ["42", "None", "(1, 2)"])],
    "rel()": [("rel({bad})", "fraction", ['"abc"', "None", "True"])],
    "Element.pos=": [("box.pos = {bad}", None, ['"ab"', "(1,)", "42", "None"])],
    "Element.origin=": [("box.origin = {bad}", None, ['"nosuch"', "(1,)", "42", "None"])],
    **{
        f"Element.{name}=": [(f"box.{name} = {{bad}}", None, ['"ab"', "None", "[1]"])]
        for name in ("left", "right", "top", "bottom", "center_x", "center_y")
    },
    **{
        f"Element.{name}=": [(f"box.{name} = {{bad}}", None, ['"ab"', "(1,)", "None", "42"])]
        for name in (
            "top_left", "top_center", "top_right", "left_center", "center", "right_center",
            "bottom_left", "bottom_center", "bottom_right",
        )
    },
    # ---- nodes ----
    "NodeRef.x=": [("wave.nodes[0].x = {bad}", None, NUMBER)],
    "NodeRef.y=": [("wave.nodes[0].y = {bad}", None, NUMBER)],
    "NodeRef.in_=": [("wave.nodes[1].in_ = {bad}", None, HANDLE)],
    "NodeRef.out=": [("wave.nodes[1].out = {bad}", None, HANDLE)],
    "NodeRef.smooth=": [("wave.nodes[1].smooth = {bad}", None, BOOLEAN)],
    "NodeRef.move()": [
        ("wave.nodes[0].move({bad}, 0)", "dx", NUMBER),
        ("wave.nodes[0].move(0, {bad})", "dy", NUMBER),
    ],
    "NodeList.__getitem__()": [("wave.nodes[{bad}]", "index", INDEX_NODES)],
    # ---- collections ----
    "SceneRef.__getitem__()": [("scene[{bad}]", "path", ["42", "None", "\"nosuch\""])],
    "Collection.__getitem__()": [("scene.elements[{bad}]", "index", ['"a"', "None", "999"])],
    "Collection.align()": [("scene.pick('box', 'other').align({bad})", "edge", ['"diagonal"', "42"])],
    "Collection.align_to()": [
        ("scene.pick('box', 'other').align_to(x={bad})", "x", ['"abc"', "True", "[1]"]),
        ("scene.pick('box', 'other').align_to(x=0.5, to={bad})", "to", ["42", '"box"']),
    ],
    "Collection.center_on_slide()": [
        ("scene.pick('box', 'other').center_on_slide(keep={bad})", "keep", ['"yes"', "1", "None"]),
    ],
    "Collection.arrange_grid()": [
        ("scene.pick('box', 'other').arrange_grid({bad})", "cols", INTEGER + ["0"]),
        ("scene.pick('box', 'other').arrange_grid(2, gap={bad})", "gap", NUMBER),
        ("scene.pick('box', 'other').arrange_grid(2, at={bad})", "at", ['"ab"', "(1,)", '(1, "a")', "42"]),
    ],
    "Collection.born_here()": [
        ("scene.pick('box').born_here(fade={bad})", "fade", ['"abc"', "True", "-1"]),
        ("scene.pick('box').born_here(wipe={bad})", "wipe", ['"diagonal"', '("right", -1)', "42"]),
    ],
    "Collection.reveal()": [
        ("scene.pick('box', 'other').reveal(direction={bad})", "direction", ['"diagonal"', "42"]),
        ("scene.pick('box', 'other').reveal(duration={bad})", "duration", ['"abc"', "-1"]),
    ],
    "Collection.hide()": [
        ("scene.pick('box', 'other').hide(direction={bad})", "direction", ['"diagonal"', "42"]),
        ("scene.pick('box', 'other').hide(duration={bad})", "duration", ['"abc"', "-1"]),
    ],
    "Collection.distribute_h()": [("scene.pick('box', 'other').distribute_h(gap={bad})", "gap", ['"abc"', "True"])],
    "Collection.distribute_v()": [("scene.pick('box', 'other').distribute_v(gap={bad})", "gap", ['"abc"', "True"])],
    "Collection.find()": [("scene.elements.find({bad})", "predicate", ["42", "None"])],
    "Collection.group()": [("scene.pick('box', 'other').group(name={bad})", "name", NAME)],
    "Collection.key()": [
        ("scene.pick('box').key(x={bad})", "x", NUMBER),
        ("scene.pick('box').key({bad}, at=0)", "name", ["42", '"nosuch"']),
    ],
    "Collection.shift_keys()": [
        ("scene.pick('box').shift_keys({bad})", "by", NUMBER),
        ("scene.pick('box').shift_keys(0.1, {bad})", "name", ["42", '"nosuch"']),
        ("scene.pick('box').shift_keys(0.1, at={bad})", "at", ['"abc"', "True", "-1", "[]"]),
        ("scene.pick('box').shift_keys(0.1, segment={bad})", "segment", SEGMENT[:1] + ["99"]),
    ],
    "Collection.stretch_keys()": [
        ("scene.pick('box').stretch_keys({bad})", "factor", POSITIVE),
        ("scene.pick('box').stretch_keys(2, about={bad})", "about", NON_NEGATIVE[:1] + ["-5"]),
    ],
    "Collection.ease_keys()": [
        ("scene.pick('box').ease_keys({bad})", "ease", ['"wobbly"', "42"]),
    ],
    "Collection.clear_key()": [
        ("scene.pick('box').clear_key({bad})", "name", ["42", '"nosuch"']),
        ('scene.pick(\'box\').clear_key("x", at={bad})', "at", ['"abc"', "-1"]),
    ],
    "Collection.clear_keys()": [
        ("scene.pick('box').clear_keys({bad})", "name", ["42", '"nosuch"']),
        ("scene.pick('box').clear_keys(at={bad})", "at", ['"abc"', "-1"]),
    ],
    "Collection.move()": [
        ("scene.pick('box').move({bad}, 0)", "dx", NUMBER),
        ("scene.pick('box').move(0, {bad})", "dy", NUMBER),
    ],
    "Collection.stagger_births()": [
        ("scene.pick('box', 'other').stagger_births(cues=True, fade={bad})", "fade", ['"abc"', "True", "[1]", "-5"]),
        ("scene.pick('box', 'other').stagger_births(start={bad})", "start", ['"nosuchcue"', "99"]),
        ("scene.pick('box', 'other').stagger_births(wipe={bad})", "wipe", ['"diagonal"', '("right", -1)', "42"]),
        ("scene.pick('box', 'other').stagger_births(order={bad})", "order", ['"diagonal"', "42"]),
        ("scene.pick('box', 'other').stagger_births(cues={bad})", "cues", BOOLEAN),
    ],
    # ---- segments, the playhead, scenes, the project ----
    "Segment.cue=": [("scene.segments[1].cue = {bad}", None, ["42", '"has space"'])],
    "Segment.duration=": [("scene.segments[1].duration = {bad}", None, ["-1", "\"1.5\"", "float(\"nan\")"])],
    "Segments.__getitem__()": [("scene.segments[{bad}]", "key", ['"nosuchcue"', "None", "99"])],
    "Playhead.go()": [
        ("playhead.go({bad})", "segment", SEGMENT),
        ("playhead.go(1, {bad})", "time", ['"abc"', "True", "-1"]),
    ],
    "Playhead.segment=": [("playhead.segment = {bad}", None, SEGMENT)],
    "Playhead.time=": [("playhead.time = {bad}", None, ['"abc"', "None", "True", "-1"])],
    "Scenes.__getitem__()": [("project.scenes[{bad}]", "key", ['"nosuchscene"', "None", "99"])],
    "Project.add_scene()": [("project.add_scene(name={bad})", "name", ["42", '"has space"'])],
    "Project.background=": [("project.background = {bad}", None, COLOR + ["None"])],
    "Project.editors=": [("project.editors = {bad}", None, ["42", '{"kra": 42}', '{"kra": [42]}'])],
    "cue()": [("cue({bad})", "name", ["42", '"has space"'])],
    "export_package()": [("export_package({bad})", "path", ["3", "True", "[1]", 'b"talk"'])],
    "export_pdf()": [("export_pdf({bad})", "path", ["3", "True", "[1]", 'b"talk"'])],
}

# Members that take no arguments, or only read. `SceneRef.Col()` is an alias of `Column()`,
# which reports errors under that name, so its cases are those of Column().
NO_ARGUMENTS = {
    "Project.edit()", "Project.edit_prologue()", "Project.setup_code_editor()", "SceneRef.Col()", "SceneRef.delete()", "SceneRef.open()", "SceneRef.elements", "SceneRef.all_elements", "SceneRef.id",
    "SceneRef.segments",
    "Element.zoom_out()", "SceneRef.zoom_out()", "SceneRef.clear_keys()",
    "Element.always()", "Element.alive", "Element.children", "Element.descendants", "Element.delete()",
    "Element.edit()", "Element.generator", "Element.params", "Element.ports", "Element.outputs", "Element.stale", "Element.regenerate()", "Element.id", "Element.kind", "Element.nodes", "Element.parent",
    "Element.scene", "Element.select()", "Element.ungroup()",
    "Collection.__iter__()", "Collection.__len__()", "Collection.always()",
    "Collection.delete()", "Collection.select()",
    "Element.ref", "Element.full_name", "Slide.ref", "Element.vars", "Slide.vars", "Project.constants",
    "Element.overrides", "Element.ascent", "Element.baseline", "Project.styles", "Styles.__iter__()", "Styles.__len__()", "Style.name",
    "Style.chain", "Style.delete()", "Part.baseline", "Part.h", "Part.w", "Part.x", "Part.y",
    *(
        f"{cls}.{name}"
        for cls in ("Part", "Slide")
        for name in (
            "left", "right", "top", "bottom", "center_x", "center_y", "top_left", "top_center",
            "top_right", "left_center", "center", "right_center", "bottom_left",
            "bottom_center", "bottom_right",
        )
    ),
    "Segment.delete_cue()", "Segment.number",
    "Segments.__iter__()", "Segments.__len__()",
    "Scenes.__iter__()", "Scenes.__len__()",
    "Project.resolution", "Project.scenes",
    "NodeList.__iter__()", "NodeList.__len__()",
    "undo()", "redo()", "reload_prologue()",
    "Element.copy()", "Element.cut()", "Element.send_forward()", "Element.send_backward()",
    "Element.send_to_front()", "Element.send_to_back()", "Element.expand()", "Collection.expand()",
    "Collection.copy()", "Collection.cut()", "Collection.send_forward()",
    "Collection.send_backward()", "Collection.send_to_front()", "Collection.send_to_back()",
}
