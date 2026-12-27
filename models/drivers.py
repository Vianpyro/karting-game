"""Ten wooden peg drivers. Each one is built around the point where it sits, facing +Y."""

import math

from lib import ball, box, join, lathe, ring, rod, tube
from parts import (ASH, BEECH, CHERRY, CREAM, DARK, GOLD, INK, LEATHER, OAK, STRAW, WALNUT, WOOL, of)

HEAD = (0, 0.04, 0.88)
AUBURN, SNOW = "#a5512d", "#efe9dc"


def _peg(skin, shirt):
    return [
        lathe([(0, 0), (0.25, 0), (0.29, 0.08), (0.27, 0.3), (0.2, 0.52), (0.13, 0.62), (0, 0.62)], shirt, sides=24),
        rod((-0.22, 0.04, 0.44), (-0.17, 0.56, 0.4), 0.06, shirt),
        rod((0.22, 0.04, 0.44), (0.17, 0.56, 0.4), 0.06, shirt),
        ball((-0.17, 0.6, 0.42), 0.085, CREAM, segments=12, rings=8),
        ball((0.17, 0.6, 0.42), 0.085, CREAM, segments=12, rings=8),
        ball(HEAD, 0.34, skin, segments=28, rings=16),
        ball((-0.12, 0.355, 0.84), 0.055, DARK, (1, 0.6, 1.35), 12, 8),
        ball((0.12, 0.355, 0.84), 0.055, DARK, (1, 0.6, 1.35), 12, 8),
    ]


def _cap(colour, reach=0.0, tilt=0.38, thick=0.025):
    """A bowl on the head. It comes further down with `reach`, and lower behind with `tilt`."""
    r = 0.34 + thick
    low = -reach
    side = [low + (math.pi / 2 - low) * i / 7 for i in range(7)]
    profile = [(0.33 * math.cos(low), r * math.sin(low))]
    profile += [(r * math.cos(a), r * math.sin(a)) for a in side] + [(0, r)]
    return lathe(profile, colour, HEAD, 28, (tilt, 0, 0))


def _moustache(colour):
    return of("felt", *[
        ball((side * 0.075, 0.375, 0.755), 0.075, colour, (1.25, 0.5, 0.55), 12, 8, (0, side * 0.35, 0))
        for side in (-1, 1)
    ])


def helmet(colour, accent):
    return [
        lathe([(0.37, 0.96), (0.385, 1.0), (0.365, 1.1), (0.3, 1.23), (0.19, 1.32), (0, 1.36)], colour, sides=28),
        ring((0, 0, 0.97), 0.37, 0.035, CREAM, segments=28),
        ball((0, -0.03, 1.16), 0.29, CREAM, (0.2, 1.22, 0.98), 20, 14),
    ]


def aviator(colour, accent):
    pieces = [
        _cap(LEATHER, 0.1),
        ring((0, 0.03, 1.02), 0.355, 0.03, DARK, (0.12, 0, 0), 28, 6),
        ring((0, 0.0, 0.585), 0.17, 0.065, CREAM, segments=20),
    ]
    for side in (-1, 1):
        pieces += [
            box((side * 0.335, 0.0, 0.76), (0.06, 0.2, 0.26), LEATHER, 0.028, (0, side * 0.12, 0), 3),
            ring((side * 0.125, 0.375, 1.06), 0.095, 0.03, GOLD, (math.pi / 2 - 0.3, 0, -side * 0.3), 18, 8),
            tube((side * 0.125, 0.375, 1.06), 0.09, 0.03, colour, (math.pi / 2 - 0.3, 0, -side * 0.3), 18),
        ]
    pieces += [
        box((0.09, -0.3, 0.56), (0.13, 0.36, 0.035), CREAM, 0.015, (0.35, 0, 0.18)),
        box((-0.06, -0.33, 0.5), (0.13, 0.4, 0.035), CREAM, 0.015, (0.12, 0, -0.14)),
    ]
    return pieces


def chef(colour, accent):
    puffs = [(0.2 * math.cos(a), 0.02 + 0.2 * math.sin(a), 1.47) for a in (math.tau * i / 7 for i in range(7))]
    return [
        lathe([(0.27, 1.12), (0.29, 1.13), (0.3, 1.38), (0, 1.4)], SNOW, (0, 0.02, 0), 28),
        ring((0, 0.02, 1.15), 0.292, 0.022, colour, segments=28),
        *of("felt", *[ball(at, 0.17, SNOW, segments=14, rings=10) for at in puffs]),
        *of("felt", ball((0, 0.02, 1.56), 0.21, SNOW, (1, 1, 0.8), 16, 10)),
        *_moustache(INK),
    ]


def crown(colour, accent):
    pieces = [
        *of("felt", _cap(colour, -0.35, 0.0, 0.03)),
        lathe([(0.27, 1.07), (0.315, 1.07), (0.335, 1.24), (0.29, 1.24), (0.27, 1.07)], GOLD, (0, 0.03, 0), 28),
        ring((0, 0.03, 1.08), 0.315, 0.03, CREAM, segments=28),
    ]
    for i in range(8):
        a = math.tau * (i + 0.5) / 8
        x, y = 0.322 * math.cos(a), 0.03 + 0.322 * math.sin(a)
        pieces += [
            tube((x, y, 1.31), 0.075, 0.17, GOLD, (0, 0, a), 4, tip=0.012),
            ball((x * 1.02, 0.03 + (y - 0.03) * 1.02, 1.41), 0.036, CREAM, segments=8, rings=6),
        ]
        b = math.tau * i / 8
        pieces.append(ball((0.332 * math.cos(b), 0.03 + 0.332 * math.sin(b), 1.17), 0.034, accent, segments=8, rings=6))
    return pieces


def beanie(colour, accent):
    wool = [
        _cap(colour, 0.0, 0.25, 0.04),
        ring((0, 0.04, 0.95), 0.36, 0.062, WOOL, (0.25, 0, 0), 28, 10),
        ball((0, -0.06, 1.33), 0.13, WOOL, segments=14, rings=10),
        ring((0, 0, 0.585), 0.18, 0.075, WOOL, segments=20),
        box((0.16, 0.2, 0.42), (0.14, 0.06, 0.32), colour, 0.025, (0.18, 0.1, 0), 2),
    ]
    return list(of("felt", *wool))


def straw(colour, accent):
    return [
        lathe([(0, 1.05), (0.42, 1.06), (0.62, 1.0), (0.63, 1.025), (0.42, 1.1), (0.3, 1.12), (0.285, 1.3),
               (0.22, 1.36), (0, 1.37)], STRAW, (0, 0.02, 0), 32, (0.1, 0, 0)),
        ring((0, -0.1, 1.14), 0.292, 0.04, colour, (0.1, 0, 0), 28),
        rod((0.06, 0.36, 0.72), (0.2, 0.52, 0.76), 0.012, STRAW, 6),
    ]


def buns(colour, accent):
    hair = [_cap(INK, 0.05, 0.62, 0.03)]
    ties = []
    for side in (-1, 1):
        hair.append(ball((side * 0.27, -0.02, 1.25), 0.16, INK, segments=16, rings=10))
        ties.append(ring((side * 0.235, -0.01, 1.165), 0.1, 0.035, colour, (0, side * 0.75, 0), 18, 8))
    return [*of("felt", *hair), *ties]


def curls(colour, accent):
    x, y, z = HEAD
    hair = []
    for i in range(46):
        up = 1 - 2 * (i + 0.5) / 46
        turn = i * math.pi * (3 - math.sqrt(5))
        flat = math.sqrt(1 - up * up)
        dx, dy = flat * math.cos(turn), flat * math.sin(turn)
        if dy * 0.9 - up * 0.75 < 0.12 and up > -0.55:
            hair.append(ball((x + 0.38 * dx, y + 0.38 * dy, z + 0.03 + 0.38 * up), 0.135, AUBURN, segments=10, rings=7))
    band = ring((0, 0.0, 1.0), 0.47, 0.05, colour, (0.35, 0, 0), 28, 8)
    return [*of("felt", *hair), band]


def wizard(colour, accent):
    beard = of(
        "felt",
        ball((0, 0.3, 0.62), 0.2, SNOW, (0.95, 0.5, 1.05), 16, 10),
        ball((0, 0.31, 0.44), 0.13, SNOW, (0.8, 0.5, 1.2), 14, 8),
    )
    stars = []
    for a, z in ((0.4, 1.26), (1.7, 1.33), (2.9, 1.22), (4.1, 1.35), (5.3, 1.24), (1.1, 1.52), (3.5, 1.55)):
        r = 0.31 * (1.86 - z) / 0.78 + 0.012
        stars.append(ball((r * math.cos(a), r * math.sin(a), z), 0.036, GOLD, segments=6, rings=4))
    return [
        *of("felt", lathe([(0, 1.05), (0.5, 1.03), (0.51, 1.05), (0.33, 1.09), (0.2, 1.38), (0.1, 1.64), (0, 1.84)],
                          colour, sides=28)),
        ring((0, 0, 1.105), 0.325, 0.032, GOLD, segments=28),
        *stars,
        *beard,
        *_moustache(SNOW),
    ]


def propeller(colour, accent):
    pieces = [
        _cap(colour, -0.12, 0.1, 0.03),
        lathe([(0, 0.95), (0.3, 0.95), (0.31, 0.975), (0, 0.99)], accent, (0, 0.2, 0.05), 24, (-0.12, 0, 0)),
        rod((0, 0, 1.22), (0, 0, 1.36), 0.025, GOLD),
        ball((0, 0, 1.385), 0.045, GOLD, segments=10, rings=6),
    ]
    for side in (-1, 1):
        pieces.append(box((side * 0.16, 0, 1.365), (0.28, 0.1, 0.022), accent, 0.01, (side * 0.45, 0, 0.35)))
    return pieces


# In the order of the places of the grid.
DRIVERS = [
    ("helmet", helmet, BEECH), ("aviator", aviator, OAK), ("chef", chef, ASH), ("crown", crown, CHERRY),
    ("beanie", beanie, BEECH), ("straw", straw, WALNUT), ("buns", buns, ASH), ("curls", curls, OAK),
    ("wizard", wizard, BEECH), ("propeller", propeller, CHERRY),
]


def build(index, colour, accent):
    _, top, skin = DRIVERS[index]
    return join("driver", [*_peg(skin, accent), *top(colour, accent)])
