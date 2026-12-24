"""blender -b --python kitchen.py -- OUTPUT

One corner of a road laid on a kitchen worktop, with its light baked in.
"""

import math
import pathlib
import random
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import bpy
from lib import ball, bake, box, export, join, lathe, mesh, reset, ring, rod, text, triangles, tube

output = sys.argv[sys.argv.index("--") + 1]
random.seed(7)
reset()

CREAM, SUGAR, PINK, INK = "#fff1d2", "#fffaf0", "#ff7f9c", "#2f3354"
ROAD, LINE, TEAL, MUSTARD, TOMATO = "#4a5078", "#ffe9b0", "#3fa7a0", "#f4b53f", "#e4513d"
CRUST, CRUMB, WOOD, STEEL = "#b8692f", "#f3cd8a", "#cf955a", "#c3ccd6"
HALF_WIDTH = 4.5


def centre(t):
    """A straight, a right-hand bend of radius 14, a straight. t runs from 0 to 1."""
    straight, radius = 26.0, 14.0
    arc = radius * math.pi / 2
    s = t * (2 * straight + arc)
    if s < straight:
        return 0.0, s - straight, 0.0
    if s < straight + arc:
        a = (s - straight) / radius
        return radius * (1 - math.cos(a)), radius * math.sin(a), a
    return radius + s - straight - arc, radius, math.pi / 2


def beside(t, offset, z=0.0):
    x, y, a = centre(t)
    return x + offset * math.cos(a), y - offset * math.sin(a), z


def worktop():
    step, n = 0.9, 80
    vertices = [((i - 34) * step, (j - 34) * step, 0) for j in range(n + 1) for i in range(n + 1)]
    faces = [
        (j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i)
        for j in range(n)
        for i in range(n)
    ]
    planks = ["#dca469", "#d59a5e", "#e2ad73", "#d8a065"]
    return mesh("worktop", vertices, faces, lambda c: planks[int((c.x + 100) // 3.6 * 7) % 4])


def road():
    offsets = [-4.5, -4.1, -3.8, -2.5, -1.2, -0.17, 0.17, 1.2, 2.5, 3.8, 4.1, 4.5]
    rows = 132
    vertices = [beside(r / rows, o, 0.06) for r in range(rows + 1) for o in offsets]
    width = len(offsets)
    faces, colours = [], []
    for r in range(rows):
        for c in range(width - 1):
            a = r * width + c
            faces.append((a, a + 1, a + width + 1, a + width))
            dash = c == 5 and r % 6 < 3
            colours.append(LINE if dash or c in (1, width - 3) else ROAD)
    ob = mesh("road", vertices, faces, ROAD)
    ob.data.color_attributes.remove(ob.data.color_attributes["Base"])
    from lib import paint

    order = iter(colours)
    return paint(ob, lambda _: next(order))


def kerbs():
    count = 62
    for i in range(count):
        t = (i + 0.5) / count
        for side in (-1, 1):
            x, y, z = beside(t, side * (HALF_WIDTH + 0.5), 0.36)
            box(
                (x, y, z),
                (0.72, 0.95, 0.7),
                SUGAR if i % 2 else PINK,
                0.09,
                (0, 0, -centre(t)[2] + random.uniform(-0.07, 0.07)),
                1,
            )


def mug(at, colour, band, turn):
    x, y = at
    lathe(
        [(0, 0.0), (2.0, 0.0), (2.25, 0.2), (2.3, 1.0), (2.3, 1.3), (2.3, 3.0), (2.3, 3.3), (2.3, 4.7),
         (2.2, 4.85), (2.05, 4.75), (2.0, 3.9), (0, 3.9)],
        lambda c: band if 1.0 < c.z < 3.3 and math.hypot(c.x, c.y) > 2.1
        else "#5b321f" if c.z > 3.85 and math.hypot(c.x, c.y) < 1.95 else colour,
        (x, y, 0),
        36,
    )
    ring((x + 2.5 * math.cos(turn), y + 2.5 * math.sin(turn), 2.5), 1.15, 0.3, colour,
         (math.pi / 2, 0, turn), 24, 10)


def toast(at, turn, size=1.0):
    outline = [(-1.5, 0), (1.5, 0), (1.6, 0.2), (1.6, 2.1), (1.9, 2.5), (1.85, 3.0), (1.4, 3.35),
               (0.6, 3.5), (-0.6, 3.5), (-1.4, 3.35), (-1.85, 3.0), (-1.9, 2.5), (-1.6, 2.1), (-1.6, 0.2)]
    n = len(outline)

    def slab(scale, depth, colour):
        vertices = [
            (x * scale * size, d, (1.7 + (z - 1.7) * scale) * size)
            for d in (-depth, depth)
            for x, z in outline
        ]
        faces = [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))]
        faces += [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
        mesh("toast", vertices, faces, colour, at, turn)

    slab(1.0, 0.28 * size, CRUST)
    slab(0.86, 0.3 * size, CRUMB)


def toaster(at, turn):
    group = [
        box((0, 0, 2.6), (7.4, 4.0, 4.4), TEAL, 0.9, segments=4),
        box((0, 0, 0.35), (6.8, 3.4, 0.5), INK, 0.12),
        box((0, -0.85, 4.8), (5.2, 0.75, 0.12), INK, 0.04),
        box((0, 0.85, 4.8), (5.2, 0.75, 0.12), INK, 0.04),
        box((0, -2.02, 1.5), (5.6, 0.12, 0.35), CREAM, 0.05),
        box((3.85, 0, 3.4), (0.5, 0.9, 0.4), CREAM, 0.12),
        tube((3.75, 0, 1.6), 0.45, 0.3, CREAM, (0, math.pi / 2, 0), 18, 0.06),
    ]
    ob = join("toaster", group)
    ob.location, ob.rotation_euler = at, (0, 0, turn)
    for offset in (-0.85, 0.85):
        toast(
            (at[0] - offset * math.sin(turn), at[1] + offset * math.cos(turn), 3.2),
            (0, 0, turn),
        )


def cereal(at, turn):
    group = [
        box((0, 0, 4.6), (6.0, 2.0, 9.2), MUSTARD, 0.08),
        box((0, -1.0, 6.9), (5.0, 0.12, 1.9), TOMATO, 0.05),
        text("ZOOPS", (0, -1.09, 6.9), 1.45, CREAM, (math.pi / 2, 0, 0), 0.04),
        lathe([(0, 0), (1.0, 0.05), (1.9, 0.9), (2.05, 1.0), (1.8, 0.9), (0, 0.8)], CREAM,
              (0, -1.15, 1.6), 24),
    ]
    group += [
        ring((x, -1.25, z), 0.42, 0.18, c, (math.pi / 2 + 0.3, 0.3 * x, 0), 14, 8)
        for x, z, c in [(-1.0, 2.9, TOMATO), (0.1, 3.3, TEAL), (1.1, 2.9, PINK), (-0.4, 4.2, PINK),
                        (0.9, 4.6, TOMATO)]
    ]
    ob = join("cereal", group)
    ob.location, ob.rotation_euler = at, (0, 0, turn)


def plates(at):
    for i, colour in enumerate([CREAM, TEAL, CREAM, PINK]):
        lathe([(0, 0), (1.6, 0), (2.9, 0.38), (3.0, 0.45), (2.9, 0.5), (1.7, 0.18), (0, 0.16)], colour,
              (at[0] + 0.1 * (i % 2), at[1], 0.05 + i * 0.4), 36)


def shaker(at, colour):
    lathe([(0, 0), (0.95, 0), (1.05, 0.15), (0.8, 2.2), (0.8, 2.3)], colour, (*at, 0), 24)
    lathe([(0.88, 2.3), (0.9, 2.7), (0.7, 3.15), (0, 3.3)], STEEL, (*at, 0), 24)
    for a in range(5):
        ball((at[0] + 0.35 * math.cos(a * 1.257), at[1] + 0.35 * math.sin(a * 1.257), 3.2), 0.07, INK,
             segments=8, rings=6)


def orange(at, radius):
    ball((*at, radius * 0.97), radius, "#ff9130", segments=24, rings=16)
    ball((*at, radius * 1.93), radius * 0.13, "#6f8b3a", segments=8, rings=6)


def spoon():
    """The barrier outside the bend."""
    points = [beside(0.36 + 0.022 * i, -7.2 - 0.12 * (i - 5) ** 2, 0.5) for i in range(11)]
    start, end = points[1], points[9]
    rod(start, end, 0.36, WOOD, 14, 12)
    ball(end, 1.5, WOOD, (1.35, 0.95, 0.38), 24, 12, (0, 0, math.atan2(end[1] - start[1], end[0] - start[0])))


def splashback():
    colours = ["#8fd0c8", "#a6dcd3", "#f7ecd2", "#8fd0c8", "#b5e3da"]
    box((3, 34.6, 9), (74, 0.6, 18.4), "#e9dcc2", 0)
    for i in range(18):
        for k in range(4):
            box((-31 + i * 4, 34.2, 2.4 + k * 4), (3.8, 0.4, 3.8), colours[(i * 3 + k * 5 + i * k) % 5], 0.12,
                segments=1)


def light():
    world = bpy.data.worlds.new("world")
    bpy.context.scene.world = world
    world.use_nodes = True
    background = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    background.inputs["Color"].default_value = (0.62, 0.74, 1.0, 1)
    background.inputs["Strength"].default_value = 0.75
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy, sun.angle, sun.color = 3.1, 0.09, (1.0, 0.87, 0.68)
    ob = bpy.data.objects.new("sun", sun)
    ob.rotation_euler = (math.radians(42), math.radians(-28), 0)
    bpy.context.collection.objects.link(ob)


worktop()
road()
kerbs()
toaster((-1.5, 24.5, 0), 0.12)
cereal((-10.5, 17.5, 0), 0.45)
mug((9.5, 25.5), TOMATO, CREAM, 0.3)
mug((-9.5, 3.0), CREAM, TEAL, 2.6)
plates((9.0, 4.0))
shaker((6.7, 8.6), CREAM)
shaker((18.5, 23.0), PINK)
orange((9.5, -3.5), 1.7)
orange((12.2, -1.4), 1.45)
orange((-8.6, -7.5), 1.6)
toast((-8.4, -13.0, 0.0), (-0.22, 0, 1.2))
spoon()
for t, offset in [(0.2, 6.6), (0.24, 7.3), (0.52, -6.6), (0.7, 6.8), (0.74, 7.4), (0.12, -6.4)]:
    x, y, _ = beside(t, offset)
    box((x, y, 0.45), (0.9, 0.9, 0.9), SUGAR, 0.1, (0, 0, offset), 1)
splashback()

count = triangles()
light()
join("kitchen", [ob for ob in bpy.data.objects if ob.type == "MESH"])
bake("light", 192)
export(output)
print(f"RESULT {pathlib.Path(output).name} triangles={count}")
