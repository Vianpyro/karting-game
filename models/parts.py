"""The materials, wheels and small parts that the karts and their drivers share.

Everything faces +Y, and one Blender unit is one metre of the game.
"""

import math
import pathlib
import sys

import bpy
import numpy as np

sys.path.insert(0, str(pathlib.Path(__file__).parent.parent / "spikes" / "models"))
from lib import BASE, ball, box, join, mesh, ring, rod, srgb, text, tube

CREAM, RUBBER, GOLD, STEEL, DARK = "#fff3d6", "#25232b", "#f2b632", "#c3ccd6", "#3b3947"
BEECH, OAK, CHERRY, WALNUT, ASH = "#eec08e", "#d59a5e", "#b8693f", "#7d5136", "#f3d6ae"
PLANK, PLANK_DARK, LEATHER = "#c98d52", "#a9713f", "#8a4b2f"
WOOL, INK, STRAW = "#e9dcc2", "#33291f", "#e8c572"

# What a colour is made of. Any other colour is lacquer.
MATTERS = {
    RUBBER: "rubber", GOLD: "metal", STEEL: "metal", DARK: "plastic",
    **dict.fromkeys((BEECH, OAK, CHERRY, WALNUT, ASH, PLANK, PLANK_DARK), "wood"),
    LEATHER: "plastic", WOOL: "felt", INK: "felt", STRAW: "card",
}

def of(matter, *pieces):
    """Makes the pieces of something else than what their colour stands for."""
    material = bpy.data.materials.get(matter) or bpy.data.materials.new(matter)
    for piece in pieces:
        piece.data.materials[0] = material
    return pieces


def settle(ob):
    """Gives each face the material that its colour stands for, unless `of` chose one."""
    faces = ob.data.polygons
    layer = ob.data.color_attributes[BASE].data
    known = [(np.array(srgb(code)), matter) for code, matter in MATTERS.items()]
    names = [slot.name for slot in ob.data.materials]
    chosen = []
    for face in faces:
        name = names[face.material_index]
        if name == "paint":
            colour = np.array(layer[face.loop_start].color)
            name = next((m for code, m in known if np.abs(code - colour).max() < 1e-4), "lacquer")
        chosen.append(name)
    used = sorted(set(chosen))
    ob.data.materials.clear()
    for name in used:
        ob.data.materials.append(bpy.data.materials.get(name) or bpy.data.materials.new(name))
    for face, name in zip(faces, chosen):
        face.material_index = used.index(name)


SIDEWAYS = (0, math.pi / 2, 0)
BACKWARDS = (math.pi / 2, 0, 0)


def around(sides=24, square=2.0):
    """A whole outline for `loft`. `square` above 2 flattens its sides."""
    return _arc(0, math.tau, sides, square)[:-1]


def over(sides=14, square=2.0):
    """The upper half of an outline, closed below."""
    return _arc(0, math.pi, sides, square)


def shell(start, end, thickness, sides=14, square=2.0):
    """An outline that is open like a gutter, from one angle to another."""
    outer = _arc(start, end, sides, square)
    return outer + [(u * (1 - thickness), v * (1 - thickness)) for u, v in reversed(outer)]


def _arc(start, end, sides, square):
    points = []
    for i in range(sides + 1):
        a = start + (end - start) * i / sides
        c, s = math.cos(a), math.sin(a)
        points.append((math.copysign(abs(c) ** (2 / square), c), math.copysign(abs(s) ** (2 / square), s)))
    return points


def loft(sections, colour, outline, turn=(0, 0, 0), at=(0, 0, 0), angle=50):
    """A hull through (y, height, half width, half height), each one a stretched `outline`."""
    count = len(outline)
    vertices = [(u * wide, y, z + v * tall) for y, z, wide, tall in sections for u, v in outline]
    faces = [
        (row + i, row + (i + 1) % count, row + count + (i + 1) % count, row + count + i)
        for row in range(0, count * (len(sections) - 1), count)
        for i in range(count)
    ]
    last = count * (len(sections) - 1)
    faces += [tuple(range(count)), tuple(range(last, last + count))]
    return mesh("loft", vertices, faces, colour, at, turn, angle)


def tray(back, front, colour, wall=0.05):
    """An open box from `back` to `front`, each (y, half width, bottom, top)."""
    (y0, w0, b0, t0), (y1, w1, b1, t1) = back, front
    corners = lambda in_, bottom: [
        (x, y, z)
        for x, y, z in (
            (-w0 + in_, y0 + in_, b0 + in_ if bottom else t0), (w0 - in_, y0 + in_, b0 + in_ if bottom else t0),
            (w1 - in_, y1 - in_, b1 + in_ if bottom else t1), (-w1 + in_, y1 - in_, b1 + in_ if bottom else t1),
        )
    ]
    vertices = corners(0, True) + corners(0, False) + corners(wall, False) + corners(wall, True)
    faces = [(0, 1, 2, 3), (12, 13, 14, 15)]
    faces += [
        (row + i, row + (i + 1) % 4, row + 4 + (i + 1) % 4, row + 4 + i) for row in (0, 4, 8) for i in range(4)
    ]
    return mesh("tray", vertices, faces, colour, angle=30)


def plate(number, at, radius, lean, front=False):
    """A round race number, flat when `lean` is 0 and upright at a quarter turn. It is read from
    behind, or from the front."""
    disc = join("plate", [
        tube((0, 0, 0), radius, 0.04, CREAM, sides=24, bevel=0.012),
        text(number, (0, 0, 0.022), radius * 1.4, DARK, depth=0.012),
    ])
    disc.location, disc.rotation_euler = at, (lean, 0, math.pi if front else 0)
    return disc


def steering(seat, tilt=0.58):
    """The wheel that the hands of every driver reach, whatever the kart."""
    x, y, z = seat
    return [
        rod((x, y + 0.82, z + 0.05), (x, y + 0.62, z + 0.36), 0.035, DARK),
        ring((x, y + 0.61, z + 0.38), 0.17, 0.035, DARK, (tilt, 0, 0), 18, 8),
    ]


def axle(y, z, half):
    return tube((0, y, z), 0.05, 2 * half, DARK, SIDEWAYS, 10)


def _spokes(at, side, count, length, thick, colour):
    x, y, z = at
    return [
        box((x, y + length / 2 * math.sin(a), z + length / 2 * math.cos(a)), (thick, thick * 1.3, length),
            colour, 0, (-a, 0, 0))
        for a in (math.tau * i / count for i in range(count))
    ]


def toy_wheel(side, radius, width, colour, accent):
    hub = side * width / 2
    return [
        tube((0, 0, 0), radius, width, RUBBER, SIDEWAYS, 24, 0.07),
        tube((hub, 0, 0), radius * 0.6, 0.05, CREAM, SIDEWAYS, 20, 0.015),
        ball((hub + side * 0.03, 0, 0), radius * 0.22, accent, segments=10, rings=6),
        *_spokes((hub + side * 0.02, 0, 0), side, 3, radius * 0.58, 0.04, colour),
    ]


def pram_wheel(side, radius, width, colour, accent):
    return [
        ring((0, 0, 0), radius - width / 2, width / 2, RUBBER, SIDEWAYS, 28, 8),
        ring((0, 0, 0), radius - width * 1.05, width * 0.32, colour, SIDEWAYS, 28, 6),
        tube((0, 0, 0), 0.075, width * 1.9, accent, SIDEWAYS, 14, 0.015),
        *_spokes((0, 0, 0), side, 8, radius - width, 0.028, CREAM),
    ]


def wire_wheel(side, radius, width, colour, accent):
    hub = side * width * 0.22
    return [
        ring((0, 0, 0), radius - width / 2, width / 2, RUBBER, SIDEWAYS, 28, 10),
        tube((0, 0, 0), radius - width * 0.8, width * 0.34, CREAM, SIDEWAYS, 24, 0.01),
        ring((hub, 0, 0), radius - width * 0.98, 0.022, STEEL, SIDEWAYS, 24, 6),
        *_spokes((hub, 0, 0), side, 10, radius - width, 0.022, STEEL),
        tube((hub + side * 0.05, 0, 0), 0.07, 0.12, GOLD, SIDEWAYS, 8, 0.012),
        box((hub + side * 0.11, 0, 0), (0.035, 0.045, 0.24), GOLD, 0.012),
    ]


def farm_wheel(side, radius, width, colour, accent):
    hub = side * width * 0.36
    lugs = []
    for i in range(14):
        a = math.tau * i / 14
        for half in (-1, 1):
            b = a + half * 0.11
            lugs.append(box(
                (half * width * 0.23, radius * math.sin(b), radius * math.cos(b)),
                (width * 0.5, 0.075, 0.07), RUBBER, 0.012, (-b, 0, half * 0.45), 1,
            ))
    return [
        tube((0, 0, 0), radius, width, RUBBER, SIDEWAYS, 28, 0.06),
        *lugs,
        tube((hub, 0, 0), radius * 0.62, width * 0.34, accent, SIDEWAYS, 24, 0.03),
        tube((hub + side * width * 0.17, 0, 0), radius * 0.26, 0.05, CREAM, SIDEWAYS, 16, 0.015),
        *[ball((hub + side * width * 0.18, radius * 0.43 * math.sin(a), radius * 0.43 * math.cos(a)), 0.035,
               CREAM, segments=8, rings=5) for a in (math.tau * i / 6 for i in range(6))],
    ]


def wheels(make, front, rear, colour, accent):
    """`front` and `rear` are (distance from the middle, y, radius, width)."""
    made = []
    for name, (out, y, radius, width) in (("front", front), ("rear", rear)):
        for hand, side in (("left", -1), ("right", 1)):
            wheel = join(f"wheel_{name}_{hand}", make(side, radius, width, colour, accent))
            wheel.location = (side * out, y, radius)
            made.append(wheel)
    return made

