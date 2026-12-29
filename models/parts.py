"""The coats, wheels and small parts that the karts and their drivers share."""

import math

from mathutils import Euler, Vector

from shapes import Coat, anchor, ball, box, cut, join, ring, rod, text, tube

PAINT = Coat("#ffffff", "lacquer", "paint")
ACCENT = Coat("#ffffff", "lacquer", "accent")
SKIN = Coat("#ffffff", "wood", "skin")
LAMP = Coat("#fff2d6", "ceramic", "lamp")

CREAM, RED = Coat("#fff3d6", "lacquer"), Coat("#d9482f", "lacquer")
RUBBER, DARK, LEATHER = Coat("#25232b", "rubber"), Coat("#3b3947", "plastic"), Coat("#8a4b2f", "plastic")
GOLD, STEEL = Coat("#f2b632", "metal"), Coat("#c3ccd6", "metal")
PLANK, PLANK_DARK = Coat("#c98d52", "wood"), Coat("#a9713f", "wood")
WOOL, SNOW = Coat("#e9dcc2", "felt"), Coat("#efe9dc", "felt")
INK, AUBURN = Coat("#33291f", "felt"), Coat("#a5512d", "felt")
STRAW, BEECH = Coat("#e8c572", "card"), Coat("#f3d9ae", "wood")

SIDEWAYS = (0, math.pi / 2, 0)
BACKWARDS = (math.pi / 2, 0, 0)


def plate(name, at, radius, lean, front=False):
    """A disc for the race number, flat when `lean` is 0 and upright at a quarter turn. It is read
    from behind, or from the front."""
    turn = (lean, 0, math.pi if front else 0)
    face = (0, (1 if front else -1) * math.sin(lean) * 0.022, math.cos(lean) * 0.022)
    anchor(name, [a + b for a, b in zip(at, face)], turn, radius)
    return tube(at, radius, 0.04, CREAM, turn, 24, 0.012)


def flip_clock(name, at, lean, size=0.24):
    """A wooden case for the leaves that tell the speed, which hang from a brass pin. It is read
    from behind."""
    turn = (lean, 0, 0)
    middle, turned = Vector(at), Euler(turn).to_matrix()

    def on(x, y, z):
        return tuple(middle + turned @ Vector((x, y, z)))

    anchor(name, on(0, 0, 0.04), turn, size)
    pieces = [box(at, (0.78, 0.37, 0.04), PLANK_DARK, 0.02, turn)]
    for side in (-1, 1):
        pieces.append(box(on(side * 0.37, 0, 0.04), (0.04, 0.37, 0.06), PLANK_DARK, 0, turn))
        pieces.append(box(on(0, side * 0.17, 0.04), (0.72, 0.03, 0.06), PLANK_DARK, 0, turn))
    pieces.append(rod(on(-0.36, 0, 0.045), on(0.36, 0, 0.045), 0.011, GOLD, 6))
    return pieces


def leaves():
    """The two halves of every card of a flip clock, around the pin they hang from."""
    for face in (*"0123456789", "blank"):
        for half, side in (("top", 1), ("bottom", -1)):
            pieces = [box((0, side * 0.315, 0), (0.9, 0.57, 0.06), BEECH, 0)]
            if face != "blank":
                digit = text(face, 1.4, DARK, 0.02)
                digit.location.z = 0.035
                pieces.append(cut(digit, side))
            join(f"leaf/{face}_{half}", pieces)


def steering(seat, tilt=0.58):
    """The wheel that the hands of every driver reach, whatever the kart."""
    x, y, z = seat
    return [
        rod((x, y + 0.82, z + 0.05), (x, y + 0.62, z + 0.36), 0.035, DARK),
        ring((x, y + 0.61, z + 0.38), 0.17, 0.035, DARK, (tilt, 0, 0), 18, 8),
    ]


def axle(y, z, half):
    return tube((0, y, z), 0.05, 2 * half, DARK, SIDEWAYS, 10)


def _spokes(at, side, count, length, thick, coat):
    x, y, z = at
    return [
        box((x, y + length / 2 * math.sin(a), z + length / 2 * math.cos(a)), (thick, thick * 1.3, length),
            coat, 0, (-a, 0, 0))
        for a in (math.tau * i / count for i in range(count))
    ]


def toy_wheel(side, radius, width):
    hub = side * width / 2
    return [
        tube((0, 0, 0), radius, width, RUBBER, SIDEWAYS, 24, 0.07),
        tube((hub, 0, 0), radius * 0.6, 0.05, CREAM, SIDEWAYS, 20, 0.015),
        ball((hub + side * 0.03, 0, 0), radius * 0.22, ACCENT, segments=10, rings=6),
        *_spokes((hub + side * 0.02, 0, 0), side, 3, radius * 0.58, 0.04, PAINT),
    ]


def pram_wheel(side, radius, width):
    return [
        ring((0, 0, 0), radius - width / 2, width / 2, RUBBER, SIDEWAYS, 28, 8),
        ring((0, 0, 0), radius - width * 1.05, width * 0.32, PAINT, SIDEWAYS, 28, 6),
        tube((0, 0, 0), 0.075, width * 1.9, ACCENT, SIDEWAYS, 14, 0.015),
        *_spokes((0, 0, 0), side, 8, radius - width, 0.028, CREAM),
    ]


def wire_wheel(side, radius, width):
    hub = side * width * 0.22
    return [
        ring((0, 0, 0), radius - width / 2, width / 2, RUBBER, SIDEWAYS, 24, 8),
        tube((0, 0, 0), radius - width * 0.8, width * 0.34, CREAM, SIDEWAYS, 24, 0.01),
        ring((hub, 0, 0), radius - width * 0.98, 0.022, STEEL, SIDEWAYS, 24, 6),
        *_spokes((hub, 0, 0), side, 10, radius - width, 0.022, STEEL),
        tube((hub + side * 0.05, 0, 0), 0.07, 0.12, GOLD, SIDEWAYS, 8, 0.012),
        box((hub + side * 0.11, 0, 0), (0.035, 0.045, 0.24), GOLD, 0.012),
    ]


def farm_wheel(side, radius, width):
    hub = side * width * 0.36
    lugs = []
    for i in range(14):
        a = math.tau * i / 14
        for half in (-1, 1):
            b = a + half * 0.11
            lugs.append(box(
                (half * width * 0.23, radius * math.sin(b), radius * math.cos(b)),
                (width * 0.5, 0.075, 0.07), RUBBER, 0, (-b, 0, half * 0.45),
            ))
    return [
        tube((0, 0, 0), radius, width, RUBBER, SIDEWAYS, 28, 0.06),
        *lugs,
        tube((hub, 0, 0), radius * 0.62, width * 0.34, ACCENT, SIDEWAYS, 24, 0.03),
        tube((hub + side * width * 0.17, 0, 0), radius * 0.26, 0.05, CREAM, SIDEWAYS, 16, 0.015),
        *[ball((hub + side * width * 0.18, radius * 0.43 * math.sin(a), radius * 0.43 * math.cos(a)), 0.035,
               CREAM, segments=8, rings=5) for a in (math.tau * i / 6 for i in range(6))],
    ]


def wheels(kart, make, front, rear):
    """`front` and `rear` are (distance from the middle, y, radius, width)."""
    for name, (out, y, radius, width) in (("front", front), ("rear", rear)):
        for hand, side in (("left", -1), ("right", 1)):
            wheel = join(f"{kart}/wheel_{name}_{hand}", make(side, radius, width))
            wheel.location = (side * out, y, radius)

