"""The four karts. Each one is a `body`, a `bonnet` that turns around its origin, and four wheels.

A driver sits at `seat`, from where its hands reach the steering wheel of every kart. The race number goes on
`front`, which moves with the bonnet, and on `rear`. Flames leave from each `flame`, along its own height.
"""

import math

from parts import (ACCENT, BACKWARDS, CREAM, DARK, GOLD, LAMP, LEATHER, PAINT, PLANK, PLANK_DARK, RED, STEEL, STRAW,
                   axle, farm_wheel, flip_clock, plate, pram_wheel, steering, toy_wheel, wheels, wire_wheel)
from shapes import anchor, around, ball, box, join, loft, mesh, over, ring, rod, shell, tray, tube, wedge

UPRIGHT = math.pi / 2


def clockwork():
    """The wind-up toy of the icon."""
    seat, hinge = (0, -0.2, 0.5), (0, 0.65, 0.57)
    anchor("clockwork/seat", seat)
    anchor("clockwork/flame_1", (-0.5, -1.18, 0.59), BACKWARDS)
    anchor("clockwork/flame_2", (0.5, -1.18, 0.59), BACKWARDS)
    pieces = [
        box((0, -0.1, 0.42), (0.98, 1.6, 0.26), PAINT, 0.1),
        tray((0.64, 0.43, 0.27, 0.43), (1.395, 0.267, 0.27, 0.35), PAINT),
        box((0, 1.38, 0.27), (1.25, 0.16, 0.14), ACCENT, 0.06),
        wedge((-0.6, 0.0, 0.42), (0.3, 0.95, 0.28), ACCENT, (0.7, 0.7), 0.08),
        wedge((0.6, 0.0, 0.42), (0.3, 0.95, 0.28), ACCENT, (0.7, 0.7), 0.08),
        box((0, -0.62, 0.86), (0.86, 0.22, 0.74), PAINT, 0.11, (0.16, 0, 0)),
        box((0, -0.93, 0.36), (1.12, 0.14, 0.18), CREAM, 0.06),
        *flip_clock("clockwork/speed", (0, -0.755, 1.0), UPRIGHT + 0.16),
        axle(0.82, 0.32, 0.75),
        axle(-0.62, 0.34, 0.75),
        *steering(seat),
    ]
    for side in (-1, 1):
        pieces += [
            tube((side * 0.5, -1.0, 0.56), 0.09, 0.34, GOLD, (1.75, 0, 0), 16, 0.02),
            tube((side * 0.5, -1.17, 0.59), 0.06, 0.03, DARK, (1.75, 0, 0), 12),
            ball((side * 0.3, 1.36, 0.42), 0.085, LAMP, (1, 0.8, 1), 14, 9),
            ring((side * 0.3, 1.37, 0.42), 0.085, 0.022, GOLD, BACKWARDS, 16, 6),
        ]
    join("clockwork/body", pieces)
    lid = mesh(
        [(-0.43, 0.65, 0.43), (0.43, 0.65, 0.43), (0.267, 1.395, 0.35), (-0.267, 1.395, 0.35),
         (-0.4, 0.65, 0.57), (0.4, 0.65, 0.57), (0.24, 1.37, 0.43), (-0.24, 1.37, 0.43)],
        [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)],
        PAINT,
    )
    join("clockwork/bonnet", [lid, plate("clockwork/front", (0, 0.98, 0.525), 0.22, 0.19, front=True)], hinge)
    wheels("clockwork", toy_wheel, (0.74, 0.82, 0.31, 0.26), (0.78, -0.62, 0.38, 0.36))
    join(
        "clockwork/key",
        [
            tube((0, -1.02, 0.6), 0.05, 0.5, GOLD, BACKWARDS, 12),
            ring((-0.17, -1.3, 0.6), 0.145, 0.05, GOLD, BACKWARDS, 20, 8),
            ring((0.17, -1.3, 0.6), 0.145, 0.05, GOLD, BACKWARDS, 20, 8),
            ball((0, -1.28, 0.6), 0.075, GOLD, segments=12, rings=8),
        ],
        (0, -1.12, 0.6),
    )


def soapbox():
    """A crate on the wheels of a pram."""
    seat, hinge = (0, -0.2, 0.5), (0, 0.55, 0.84)
    anchor("soapbox/seat", seat)
    anchor("soapbox/flame_1", (-0.3, -0.92, 0.42), BACKWARDS)
    anchor("soapbox/flame_2", (0.3, -0.92, 0.42), BACKWARDS)
    pieces = [
        box((0, 0.12, 0.42), (0.74, 2.3, 0.07), PLANK_DARK, 0.02),
        box((0, 0.88, 0.35), (1.3, 0.16, 0.08), PLANK, 0.02),
        box((0, -0.66, 0.36), (1.3, 0.16, 0.08), PLANK, 0.02),
        tube((0, 0.88, 0.42), 0.07, 0.12, STEEL, sides=8, bevel=0.01),
        axle(0.88, 0.36, 0.74),
        axle(-0.66, 0.42, 0.74),
        *steering(seat),
    ]
    for side in (-1, 1):
        for i, paint in enumerate((PLANK, PAINT, PLANK)):
            z = 0.52 + i * 0.15
            pieces.append(box((side * 0.42, -0.16, z), (0.05, 1.44, 0.135), paint, 0.014))
            pieces.append(box((side * 0.34, 0.88, z), (0.05, 0.62, 0.135 if i < 2 else 0.1), PLANK, 0.014))
            for y in (-0.82, 0.5):
                pieces.append(ball((side * 0.448, y, z), 0.02, STEEL, segments=8, rings=4))
        pieces += [
            box((side * 0.37, -0.83, 0.86), (0.07, 0.07, 0.86), PLANK_DARK, 0.015),
            box((side * 0.37, 0.52, 0.66), (0.07, 0.07, 0.46), PLANK_DARK, 0.015),
            rod((side * 0.56, 0.86, 0.4), (side * 0.12, 0.44, 0.8), 0.018, STRAW, 6),
        ]
    for i, paint in enumerate((PLANK, PAINT, PLANK, PAINT, PLANK)):
        pieces.append(box((0, -0.88, 0.52 + i * 0.16), (0.84, 0.05, 0.145), paint, 0.014))
    for i in range(3):
        pieces.append(box((0, 1.19, 0.5 + i * 0.13), (0.72, 0.05, 0.12), PAINT if i == 1 else PLANK, 0.014))
    pieces += [
        *flip_clock("soapbox/speed", (0, -0.92, 0.95), UPRIGHT),
        tube((0, 1.3, 0.62), 0.13, 0.2, STEEL, BACKWARDS, 20, 0.012),
        tube((0, 1.405, 0.62), 0.11, 0.02, LAMP, BACKWARDS, 20),
        rod((0.37, -0.94, 0.5), (0.37, -1.02, 2.05), 0.022, PLANK_DARK, 8),
        ball((0.37, -1.02, 2.07), 0.045, GOLD, segments=10, rings=6),
        mesh(
            [(0.37, -1.02, 2.0), (0.37, -1.0, 1.6), (0.62, -1.16, 1.95), (0.62, -1.15, 1.67), (0.92, -1.2, 1.8),
             (0.37, -1.04, 2.0), (0.37, -1.02, 1.6), (0.62, -1.18, 1.95), (0.62, -1.17, 1.67), (0.92, -1.22, 1.8)],
            [(0, 1, 3, 2), (2, 3, 4), (5, 7, 8, 6), (7, 9, 8), (0, 2, 7, 5), (2, 4, 9, 7), (4, 3, 8, 9), (3, 1, 6, 8),
             (1, 0, 5, 6)],
            ACCENT.of("felt"),
        ),
    ]
    join("soapbox/body", pieces)
    lid = [
        box((x, 0.89, 0.875), (0.235, 0.76, 0.045), paint, 0.014)
        for x, paint in ((-0.245, PLANK), (0, PAINT), (0.245, PLANK))
    ]
    lid += [
        box((0, 0.68, 0.905), (0.7, 0.07, 0.03), PLANK_DARK, 0.01),
        plate("soapbox/front", (0, 0.98, 0.915), 0.2, 0.0, front=True),
    ]
    join("soapbox/bonnet", lid, hinge)
    wheels("soapbox", pram_wheel, (0.76, 0.88, 0.36, 0.1), (0.76, -0.66, 0.42, 0.1))


def racer():
    """A racing car of the thirties, all in one cigar."""
    seat, hinge = (0, -0.2, 0.52), (0, 0.6, 0.83)
    nose = [(0.6, 0.52, 0.355, 0.31), (0.95, 0.51, 0.315, 0.28), (1.25, 0.5, 0.255, 0.24), (1.34, 0.5, 0.22, 0.21)]
    anchor("racer/seat", seat)
    anchor("racer/flame_1", (0.5, -1.31, 0.42), BACKWARDS)
    pieces = [
        loft(
            [(-1.45, 0.62, 0.02, 0.03), (-1.32, 0.6, 0.08, 0.1), (-1.1, 0.56, 0.18, 0.2), (-0.8, 0.53, 0.3, 0.28),
             (-0.4, 0.52, 0.39, 0.32), (0.0, 0.52, 0.41, 0.33), (0.35, 0.52, 0.39, 0.325), (0.6, 0.52, 0.355, 0.31)],
            PAINT, around(28),
        ),
        loft(nose, ACCENT, shell(math.pi, math.tau, 0.14)),
        loft([(1.33, 0.5, 0.235, 0.225), (1.4, 0.5, 0.215, 0.205)], STEEL, around(28)),
        loft([(1.4, 0.5, 0.18, 0.17), (1.408, 0.5, 0.18, 0.17)], DARK, around(28)),
        loft(
            [(-0.42, 0.86, 0.17, 0.27), (-0.6, 0.86, 0.165, 0.27), (-0.9, 0.8, 0.12, 0.22), (-1.06, 0.74, 0.09, 0.16)],
            ACCENT, around(20),
        ),
        box((0, 0.57, 0.9), (0.4, 0.03, 0.17), STEEL, 0.012, (0.45, 0, 0)),
        *flip_clock("racer/speed", (0, -1.09, 0.9), UPRIGHT - 0.3),
        axle(0.86, 0.42, 0.78),
        axle(-0.68, 0.46, 0.78),
        *steering(seat),
        rod((0.47, 0.55, 0.5), (0.5, -1.3, 0.42), 0.055, STEEL, 12, 3),
        rod((0.5, -1.29, 0.42), (0.5, -1.31, 0.42), 0.035, DARK, 10),
    ]
    pieces.append(ring((0, -0.2, 0.83), 0.33, 0.045, LEATHER, segments=24, sides=6, scale=(0.88, 1.15, 0.8)))
    for x in (-0.12, -0.06, 0, 0.06, 0.12):
        pieces.append(box((x, 1.412, 0.5), (0.018, 0.02, 0.3 - abs(x) * 0.6), STEEL, 0))
    for y in (1.05, 0.9, 0.75):
        pieces.append(rod((0.28, y, 0.56), (0.47, y - 0.3, 0.5), 0.036, STEEL, 10))
    for side in (-1, 1):
        for y in (0.86, -0.68):
            pieces.append(box((side * 0.5, y, 0.36), (0.09, 0.46, 0.035), DARK, 0.012))
    join("racer/body", pieces)
    lid = [loft(nose, PAINT, over(16))]
    for y in (0.72, 1.12):
        k = (y - 0.6) / 0.74
        lid.append(loft(
            [(y, 0.52 - 0.02 * k, 0.366 - 0.115 * k, 0.32 - 0.075 * k),
             (y + 0.05, 0.518 - 0.02 * k, 0.36 - 0.115 * k, 0.316 - 0.075 * k)], LEATHER, over(16)))
    lid.append(plate("racer/front", (0, 0.95, 0.8), 0.17, 0.1, front=True))
    join("racer/bonnet", lid, hinge)
    wheels("racer", wire_wheel, (0.8, 0.86, 0.42, 0.17), (0.8, -0.68, 0.46, 0.21))


def tractor():
    """A small farm tractor, high on its rear wheels."""
    seat, hinge = (0, -0.28, 0.66), (0, 0.5, 1.0)
    anchor("tractor/seat", seat)
    anchor("tractor/flame_1", (0.31, 0.75, 1.46))
    pieces = [
        box((0, -0.2, 0.5), (0.44, 1.1, 0.3), DARK, 0.05),
        box((0, -0.3, 0.62), (1.0, 0.55, 0.07), PAINT, 0.03),
        tray((0.42, 0.25, 0.36, 0.62), (1.3, 0.23, 0.36, 0.62), DARK),
        box((0, 0.42, 0.78), (0.52, 0.12, 0.46), PAINT, 0.05),
        axle(1.02, 0.27, 0.42),
        axle(-0.55, 0.62, 0.7),
        box((0, 1.02, 0.36), (0.3, 0.16, 0.16), DARK, 0.03),
        *steering(seat),
        tube((0.31, 0.78, 0.98), 0.045, 0.86, STEEL, sides=14),
        tube((0.31, 0.78, 1.12), 0.075, 0.34, STEEL, sides=16, bevel=0.02),
        tube((0.31, 0.75, 1.44), 0.06, 0.02, STEEL, (0.6, 0, 0), 14),
        rod((0.22, 0.78, 0.6), (0.31, 0.78, 0.6), 0.045, STEEL, 12),
        # The seat, a pan with a low back.
        box((0, -0.32, 0.66), (0.56, 0.5, 0.07), ACCENT, 0.03),
        box((0, -0.62, 0.9), (0.6, 0.09, 0.5), ACCENT, 0.04, (0.14, 0, 0), 3),
        *flip_clock("tractor/speed", (0, -0.69, 0.93), UPRIGHT + 0.14),
        box((0, -0.86, 0.5), (0.14, 0.3, 0.05), DARK, 0.015),
        ball((0, -1.0, 0.56), 0.06, GOLD, segments=12, rings=8),
    ]
    for side in (-1, 1):
        pieces += [
            loft(
                [(-0.2, 0, 0.72, 0.72), (0.2, 0, 0.72, 0.72)], PAINT, shell(0.35, 2.75, 0.06, 18),
                (0, 0, UPRIGHT), (side * 0.72, -0.55, 0.62),
            ),
            box((side * 0.51, -0.55, 0.98), (0.04, 0.8, 0.5), PAINT, 0.018),
            tube((side * 0.72, -1.19, 0.98), 0.05, 0.04, RED, (UPRIGHT + 0.4, 0, 0), 12, 0.01),
        ]
    join("tractor/body", pieces)
    lid = [
        box((0, 0.88, 0.82), (0.5, 0.84, 0.4), PAINT, 0.1, segments=3),
        box((0, 0.88, 0.76), (0.515, 0.6, 0.06), ACCENT, 0.012),
        box((0, 1.3, 0.8), (0.4, 0.04, 0.3), CREAM, 0.015),
        plate("tractor/front", (0, 0.86, 1.03), 0.19, 0.0, front=True),
    ]
    for i in range(5):
        lid.append(box((0, 1.322, 0.69 + i * 0.054), (0.33, 0.015, 0.022), DARK, 0))
    for side in (-1, 1):
        lid += [
            tube((side * 0.31, 1.18, 0.84), 0.1, 0.16, PAINT, (-UPRIGHT, 0, 0), 18, 0.03),
            tube((side * 0.31, 1.265, 0.84), 0.08, 0.02, LAMP, BACKWARDS, 18),
        ]
    join("tractor/bonnet", lid, hinge)
    wheels("tractor", farm_wheel, (0.46, 1.02, 0.27, 0.2), (0.76, -0.55, 0.6, 0.34))


KARTS = (clockwork, soapbox, racer, tractor)
