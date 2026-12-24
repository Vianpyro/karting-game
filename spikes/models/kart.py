"""blender -b --python kart.py -- OUTPUT NUMBER COLOUR ACCENT

A wind-up toy kart and its peg driver, facing +Y.
"""

import math
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from lib import ball, bake, box, export, join, lathe, reset, ring, rod, text, triangles, tube, wedge

output, number, colour, accent = sys.argv[sys.argv.index("--") + 1 :]
CREAM, RUBBER, GOLD, WOOD, DARK = "#fff3d6", "#25232b", "#f2b632", "#eec08e", "#3b3947"
SIDEWAYS = (0, math.pi / 2, 0)
BACKWARDS = (math.pi / 2, 0, 0)

reset()

body = [
    box((0, -0.05, 0.42), (0.98, 1.7, 0.26), colour, 0.1, segments=3),
    wedge((0, 1.02, 0.42), (0.86, 0.75, 0.3), colour, (0.62, 0.5), 0.09),
    box((0, 1.36, 0.27), (1.25, 0.16, 0.14), accent, 0.06, segments=3),
    wedge((-0.6, 0.0, 0.42), (0.3, 0.95, 0.28), accent, (0.7, 0.7), 0.08),
    wedge((0.6, 0.0, 0.42), (0.3, 0.95, 0.28), accent, (0.7, 0.7), 0.08),
    box((0, -0.62, 0.86), (0.86, 0.22, 0.74), colour, 0.11, turn=(0.16, 0, 0), segments=3),
    box((0, -0.93, 0.36), (1.12, 0.14, 0.18), CREAM, 0.06, segments=3),
    tube((-0.5, -1.0, 0.56), 0.09, 0.34, GOLD, (1.75, 0, 0), 14, 0.02),
    tube((0.5, -1.0, 0.56), 0.09, 0.34, GOLD, (1.75, 0, 0), 14, 0.02),
    tube((-0.5, -1.17, 0.59), 0.06, 0.03, DARK, (1.75, 0, 0), 12),
    tube((0.5, -1.17, 0.59), 0.06, 0.03, DARK, (1.75, 0, 0), 12),
    tube((0, 0.98, 0.56), 0.23, 0.05, CREAM, (-0.2, 0, 0), 22, 0.015),
    text(number, (0, 0.98, 0.595), 0.34, DARK, (0.2, 0, math.pi), 0.012),
    tube((0, 0.82, 0.32), 0.05, 1.5, DARK, SIDEWAYS, 10),
    tube((0, -0.62, 0.34), 0.05, 1.5, DARK, SIDEWAYS, 10),
    rod((0, 0.62, 0.55), (0, 0.42, 0.86), 0.035, DARK),
    ring((0, 0.41, 0.88), 0.17, 0.035, DARK, (0.58, 0, 0), 18, 8),
    # Driver: a turned wooden peg, helmeted, whose crest reads from behind.
    lathe(
        [(0, 0.5), (0.25, 0.5), (0.29, 0.58), (0.27, 0.8), (0.2, 1.02), (0.13, 1.12), (0, 1.12)],
        accent,
        (0, -0.2, 0),
        20,
    ),
    rod((-0.22, -0.16, 0.94), (-0.17, 0.36, 0.9), 0.06, accent),
    rod((0.22, -0.16, 0.94), (0.17, 0.36, 0.9), 0.06, accent),
    ball((-0.17, 0.4, 0.92), 0.085, CREAM, segments=12, rings=8),
    ball((0.17, 0.4, 0.92), 0.085, CREAM, segments=12, rings=8),
    ball((0, -0.16, 1.38), 0.34, WOOD, segments=24, rings=14),
    ball((-0.12, 0.155, 1.34), 0.055, DARK, (1, 0.6, 1.35), 10, 8),
    ball((0.12, 0.155, 1.34), 0.055, DARK, (1, 0.6, 1.35), 10, 8),
    lathe(
        [(0.37, 1.46), (0.385, 1.5), (0.365, 1.6), (0.3, 1.73), (0.19, 1.82), (0, 1.86)],
        colour,
        (0, -0.2, 0),
        24,
    ),
    ring((0, -0.2, 1.47), 0.37, 0.035, CREAM, segments=24),
    ball((0, -0.23, 1.66), 0.29, CREAM, (0.2, 1.22, 0.98), 16, 12),
    box((0, -0.745, 0.99), (0.56, 0.05, 0.42), CREAM, 0.02, (0.16, 0, 0)),
    text(number, (0, -0.775, 0.99), 0.46, DARK, (math.pi / 2 + 0.16, 0, 0), 0.015),
]
join("body", body)

for name, x, y, radius, width in [
    ("wheel_front_left", -0.74, 0.82, 0.31, 0.26),
    ("wheel_front_right", 0.74, 0.82, 0.31, 0.26),
    ("wheel_rear_left", -0.78, -0.62, 0.38, 0.36),
    ("wheel_rear_right", 0.78, -0.62, 0.38, 0.36),
]:
    side = math.copysign(1, x)
    hub = x + side * width / 2
    parts = [
        tube((x, y, radius), radius, width, RUBBER, SIDEWAYS, 20, 0.07),
        tube((hub, y, radius), radius * 0.6, 0.05, CREAM, SIDEWAYS, 18, 0.015),
        ball((hub + side * 0.03, y, radius), radius * 0.22, accent, segments=10, rings=6),
    ]
    parts += [
        box(
            (hub + side * 0.02, y + 0.4 * radius * math.sin(a), radius + 0.4 * radius * math.cos(a)),
            (0.035, 0.05, radius * 0.4),
            colour,
            0,
            (-a, 0, 0),
        )
        for a in (0, math.tau / 3, 2 * math.tau / 3)
    ]
    join(name, parts, (x, y, radius))

key = (0, -1.12, 0.6)
join(
    "key",
    [
        tube((0, -0.98, 0.6), 0.05, 0.42, GOLD, BACKWARDS, 12),
        ring((-0.17, -1.24, 0.6), 0.145, 0.05, GOLD, BACKWARDS, 18, 8),
        ring((0.17, -1.24, 0.6), 0.145, 0.05, GOLD, BACKWARDS, 18, 8),
        ball((0, -1.22, 0.6), 0.075, GOLD, segments=12, rings=8),
    ],
    key,
)

count = triangles()
bake("occlusion", 64)
export(output)
print(f"RESULT {pathlib.Path(output).name} triangles={count}")
