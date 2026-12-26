"""blender -b --python scene.py -- DIRECTION OUTPUT_DIR [SAMPLES] [SHOT...]

The accepted kitchen corner and karts of spikes/models, dressed in one of three art directions.
Shots: hero, turn, v1 to v10, swatches. All of them by default.
"""

import math
import pathlib
import runpy
import sys

HERE = pathlib.Path(__file__).parent
MODELS = HERE.parent / "models"
sys.path.insert(0, str(MODELS))

import bpy
import lib
import numpy as np

direction, output, *rest = sys.argv[sys.argv.index("--") + 1 :]
samples = int(rest[0]) if rest else 64
wanted = rest[1:]
output = pathlib.Path(output).resolve()
output.mkdir(parents=True, exist_ok=True)

# Colours of the models, by the material they stand for.
PLANKS = ("#dca469", "#d59a5e", "#e2ad73", "#d8a065")
TILES = ("#8fd0c8", "#a6dcd3", "#f7ecd2", "#b5e3da")
KITCHEN = {
    **dict.fromkeys(PLANKS, "wood"), **dict.fromkeys(TILES, "ceramic"),
    "#e9dcc2": "plaster", "#4a5078": "felt", "#ffe9b0": "felt",
    "#fffaf0": "sugar", "#ff7f9c": "sugar", "#fff1d2": "ceramic", "#3fa7a0": "ceramic",
    "#e4513d": "ceramic", "#f4b53f": "card", "#b8692f": "bread", "#f3cd8a": "bread",
    "#cf955a": "wood", "#c3ccd6": "metal", "#2f3354": "plastic", "#5b321f": "plastic",
    "#ff9130": "peel", "#6f8b3a": "plastic",
}
KART = {"#25232b": "rubber", "#f2b632": "metal", "#eec08e": "wood", "#3b3947": "plastic"}

# As in apps/game/src/paint.rs.
PLAYERS = ["#fddd04", "#d45eb5", "#c3b0fc", "#f8f8f8", "#fe9f61", "#5885f8", "#42c7b1", "#a3866c",
           "#6cfe9e", "#ff451f"]
ACCENTS = ["#24506b", "#ffe2a3", "#4b2a63", "#d9482f", "#28406b", "#fff0c9", "#ffc94d", "#8fd9c4",
           "#1f5a48", "#fff0c9"]

DIRECTIONS = {
    "workshop": {
        "recolour": {
            "#4a5078": "#35525a", "#ffe9b0": "#f0dcae", "#ff7f9c": "#c4553c", "#fffaf0": "#f1e6cf",
            **dict(zip(PLANKS, ("#a9713f", "#9c6436", "#b57c48", "#a36b3b"))),
            **dict(zip(TILES, ("#e8dfc9", "#dfe0cb", "#b9c6ab", "#efe6d2"))),
        },
        "sky": ((0.62, 0.72, 1.0), 0.7),
        "sun": (4.4, 0.05, (1.0, 0.76, 0.5), (50, 0, -48)),
        "flat": False, "lamps": False, "look": "AgX - Medium High Contrast", "exposure": 0.2,
    },
    "night": {
        "recolour": {
            "#4a5078": "#33365e", "#ffe9b0": "#ffdf9a", "#ff7f9c": "#a8435f", "#fffaf0": "#d9d3e6",
            **dict(zip(PLANKS, ("#7d5136", "#71482f", "#875a3d", "#784d33"))),
            **dict(zip(TILES, ("#4f7f95", "#5b8da1", "#8b9bb5", "#466f88"))),
        },
        "sky": ((0.2, 0.3, 0.62), 0.22),
        "sun": (0.5, 0.03, (0.5, 0.65, 1.0), (50, 0, 40)),
        "flat": False, "lamps": True, "look": "AgX - Medium High Contrast", "exposure": 0.7,
    },
    "flat": {
        "recolour": {
            "#4a5078": "#3c3f8f", "#ffe9b0": "#ffffff", "#ff7f9c": "#ff5d73", "#fffaf0": "#ffffff",
            **dict.fromkeys(PLANKS, "#ffb65c"),
            **dict(zip(TILES, ("#6fd6c4", "#6fd6c4", "#fff0c4", "#8be3d2"))),
        },
        "sky": ((0.93, 0.95, 1.0), 0.75),
        "sun": (2.4, 0.01, (1.0, 0.97, 0.9), (42, 0, -40)),
        "flat": True, "lamps": False, "look": None, "exposure": 0.0,
    },
}
style = DIRECTIONS[direction]


def principled(name):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    tree = material.node_tree
    return material, tree, next(n for n in tree.nodes if n.type == "BSDF_PRINCIPLED")


class Graph:
    """Short names for the few nodes the recipes need."""

    def __init__(self, tree):
        self.tree = tree
        self.at = self.node("ShaderNodeTexCoord").outputs["Object"]

    def node(self, kind, **settings):
        node = self.tree.nodes.new(kind)
        for key, value in settings.items():
            setattr(node, key, value)
        return node

    def put(self, value, socket):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, socket)
        else:
            socket.default_value = value

    def stretch(self, scale, by=None):
        node = self.node("ShaderNodeMapping")
        self.put(by or self.at, node.inputs["Vector"])
        node.inputs["Scale"].default_value = scale
        return node.outputs["Vector"]

    def fbm(self, scale, at=None, detail=5.0, distortion=0.0, kind="FBM"):
        node = self.node("ShaderNodeTexNoise", noise_type=kind)
        self.put(at or self.at, node.inputs["Vector"])
        node.inputs["Scale"].default_value = scale
        node.inputs["Detail"].default_value = detail
        node.inputs["Distortion"].default_value = distortion
        return node.outputs[0]

    def cells(self, scale, feature="F1", at=None):
        node = self.node("ShaderNodeTexVoronoi", feature=feature)
        self.put(at or self.at, node.inputs["Vector"])
        node.inputs["Scale"].default_value = scale
        return node.outputs["Distance"]

    def fibres(self, scale, frequency, anisotropy=0.8):
        node = self.node("ShaderNodeTexGabor", gabor_type="3D")
        self.put(self.at, node.inputs["Vector"])
        node.inputs["Scale"].default_value = scale
        node.inputs["Frequency"].default_value = frequency
        node.inputs["Anisotropy"].default_value = anisotropy
        return node.outputs["Value"]

    def remap(self, value, low, high, to_low, to_high):
        node = self.node("ShaderNodeMapRange")
        self.put(value, node.inputs["Value"])
        for name, x in (("From Min", low), ("From Max", high), ("To Min", to_low), ("To Max", to_high)):
            node.inputs[name].default_value = x
        return node.outputs["Result"]

    def times(self, a, b):
        node = self.node("ShaderNodeMath", operation="MULTIPLY")
        self.put(a, node.inputs[0])
        self.put(b, node.inputs[1])
        return node.outputs[0]

    def shade(self, colour, by):
        node = self.node("ShaderNodeVectorMath", operation="SCALE")
        self.put(colour, node.inputs["Vector"])
        self.put(by, node.inputs["Scale"])
        return node.outputs["Vector"]

    def mix(self, factor, a, b):
        node = self.node("ShaderNodeMix", data_type="RGBA")
        self.put(factor, node.inputs[0])
        self.put(a, node.inputs[6])
        self.put(b, node.inputs[7])
        return node.outputs[2]

    def bump(self, height, distance, below=None):
        node = self.node("ShaderNodeBump")
        self.put(height, node.inputs["Height"])
        node.inputs["Distance"].default_value = distance
        if below:
            self.put(below, node.inputs["Normal"])
        return node.outputs["Normal"]


def dress(kind):
    material, tree, shader = principled(kind)
    g = Graph(tree)
    base = g.node("ShaderNodeAttribute", attribute_name=lib.BASE).outputs["Color"]
    set_ = lambda name, value: g.put(value, shader.inputs[name])

    if style["flat"]:
        set_("Base Color", base)
        set_("Roughness", 1.0)
        set_("Specular IOR Level", 0.0)
        set_("Emission Color", base)
        set_("Emission Strength", 0.28)
        return material

    colour, normal, roughness = base, None, 0.6
    match kind:
        case "wood":
            rings = g.fbm(1.0, g.stretch((2.6, 0.22, 2.6)), 6, distortion=1.6)
            pores = g.fbm(1.0, g.stretch((38, 1.6, 38)), 3)
            tone = g.times(g.remap(rings, 0.3, 0.7, 0.72, 1.18), g.remap(pores, 0.35, 0.65, 0.86, 1.06))
            colour = g.shade(base, tone)
            normal = g.bump(pores, 0.012)
            roughness = g.remap(pores, 0.3, 0.7, 0.62, 0.42)
        case "felt":
            fibres = g.fibres(7.0, 2.2)
            tufts = g.fbm(55, detail=4)
            patches = g.fbm(0.5, detail=3, distortion=0.8)
            tone = g.times(g.remap(patches, 0.3, 0.7, 0.84, 1.14), g.remap(tufts, 0.3, 0.7, 0.8, 1.2))
            colour = g.shade(base, tone)
            normal = g.bump(tufts, 0.018, g.bump(fibres, 0.008))
            roughness = 0.95
            set_("Sheen Weight", 0.45)
            set_("Sheen Roughness", 0.5)
        case "lacquer":
            # Paint worn to the wood on the edges, where fingers and crashes reach.
            bevel = g.node("ShaderNodeBevel", samples=4)
            bevel.inputs["Radius"].default_value = 0.035
            bend = g.node("ShaderNodeVectorMath", operation="DOT_PRODUCT")
            g.put(bevel.outputs["Normal"], bend.inputs[0])
            g.put(g.node("ShaderNodeNewGeometry").outputs["Normal"], bend.inputs[1])
            worn = g.times(g.remap(bend.outputs["Value"], 0.9, 0.97, 1, 0), g.remap(g.fbm(7, detail=6), 0.52, 0.56, 0, 1))
            brushed = g.fbm(1.0, g.stretch((22, 3, 22)), 3)
            colour = g.mix(worn, g.shade(base, g.remap(brushed, 0.3, 0.7, 0.93, 1.05)), lib.srgb("#c79561"))
            normal = g.bump(brushed, 0.006)
            roughness = g.remap(g.fbm(3, detail=4), 0.35, 0.65, 0.3, 0.5)
        case "ceramic":
            glaze = g.fbm(0.45, detail=3, distortion=1.0)
            crackle = g.remap(g.cells(3.2, "DISTANCE_TO_EDGE", g.at), 0.0, 0.012, 0.9, 1.0)
            colour = g.shade(base, g.times(g.remap(glaze, 0.3, 0.7, 0.88, 1.07), crackle))
            normal = g.bump(g.fbm(0.9, detail=2), 0.05)
            roughness = 0.16
        case "sugar":
            grain = g.cells(26)
            colour = g.shade(base, g.remap(grain, 0.0, 0.8, 1.05, 0.84))
            normal = g.bump(grain, 0.018)
            roughness = 0.55
            set_("Subsurface Weight", 0.12)
        case "card":
            flutes = g.fbm(1.0, g.stretch((26, 26, 0.7)), 3)
            colour = g.shade(base, g.remap(flutes, 0.3, 0.7, 0.96, 1.03))
            normal = g.bump(flutes, 0.008)
            roughness = 0.85
        case "bread":
            crumbs = g.cells(4.5, at=g.stretch((1, 1, 1.6)))
            colour = g.shade(base, g.remap(crumbs, 0.0, 0.35, 0.66, 1.05))
            normal = g.bump(g.remap(crumbs, 0.0, 0.3, 0, 1), 0.09)
            roughness = 0.9
        case "peel":
            pores = g.remap(g.cells(7), 0.0, 0.3, 0, 1)
            normal = g.bump(pores, 0.04)
            roughness = 0.4
        case "metal":
            brushed = g.fbm(1.0, g.stretch((2, 60, 60)), 4)
            set_("Metallic", 1.0)
            roughness = g.remap(brushed, 0.3, 0.7, 0.24, 0.42)
        case "rubber":
            colour = g.shade(base, g.remap(g.fbm(6, detail=6), 0.3, 0.7, 0.7, 1.5))
            normal = g.bump(g.fbm(30, detail=3), 0.01)
            roughness = 0.8
        case "plaster":
            normal = g.bump(g.fbm(5, detail=6, kind="RIDGED_MULTIFRACTAL"), 0.03)
            roughness = 0.9
        case "plastic":
            normal = g.bump(g.fbm(35, detail=1), 0.004)
            roughness = 0.45
    set_("Base Color", colour)
    set_("Roughness", roughness)
    if normal:
        set_("Normal", normal)
    return material


materials = {}


def assign(ob, kinds, fallback, recolour):
    """Give each face the material and the colour that its original colour stands for."""
    mesh = ob.data
    layer = mesh.color_attributes[lib.BASE]
    values = np.empty(len(mesh.loops) * 4, dtype=np.float32)
    layer.data.foreach_get("color", values)
    values = values.reshape(-1, 4)
    starts = np.empty(len(mesh.polygons), dtype=np.int32)
    mesh.polygons.foreach_get("loop_start", starts)
    faces = values[starts].copy()
    key = lambda code: np.array(lib.srgb(code), dtype=np.float32)
    used = [fallback, *sorted(set(kinds.values()) - {fallback})]
    slots = np.zeros(len(faces), dtype=np.int32)
    for code, kind in kinds.items():
        slots[np.abs(faces - key(code)).max(axis=1) < 1e-4] = used.index(kind)
    original = values.copy()
    for code, new in recolour.items():
        values[np.abs(original - key(code)).max(axis=1) < 1e-4] = key(new)
    layer.data.foreach_set("color", values.ravel())
    mesh.materials.clear()
    for kind in used:
        if kind not in materials:
            materials[kind] = dress(kind)
        mesh.materials.append(materials[kind])
    mesh.polygons.foreach_set("material_index", slots)
    mesh.update()


def run(script, *arguments):
    before = set(bpy.data.objects)
    sys.argv = [script, "--", *arguments]
    runpy.run_path(str(MODELS / script), run_name="__main__")
    return [ob for ob in bpy.data.objects if ob not in before]


reset = lib.reset
lib.bake = lib.export = lambda *_: None
reset()
lib.reset = lambda: None


def centre(t):
    """The road of kitchen.py."""
    s = t * (52 + 7 * math.pi)
    if s < 26:
        return 0.0, s - 26, 0.0
    if s < 26 + 7 * math.pi:
        a = (s - 26) / 14
        return 14 * (1 - math.cos(a)), 14 * math.sin(a), a
    return s - 26 - 7 * math.pi + 14, 14.0, math.pi / 2


def on_road(t, offset):
    x, y, a = centre(t)
    return x + offset * math.cos(a), y - offset * math.sin(a), a


def light(name, kind, at, energy, colour, **settings):
    data = bpy.data.lights.new(name, kind)
    data.energy, data.color = energy, colour
    for key, value in settings.items():
        setattr(data, key, value)
    ob = bpy.data.objects.new(name, data)
    ob.location = at
    bpy.context.collection.objects.link(ob)
    return ob


def aim(ob, target):
    from mathutils import Vector

    ob.rotation_euler = (Vector(target) - ob.location).to_track_quat("-Z", "Y").to_euler()


def camera(eye, target, field, vertical=True, focus=None):
    data = bpy.data.cameras.new("camera")
    data.sensor_fit = "VERTICAL" if vertical else "HORIZONTAL"
    data.angle = field
    data.clip_end = 300
    if focus:
        data.dof.use_dof, data.dof.focus_distance, data.dof.aperture_fstop = True, focus, 0.35
    ob = bpy.data.objects.new("camera", data)
    ob.location = eye
    bpy.context.collection.objects.link(ob)
    aim(ob, target)
    return ob


def render(name, eye, size):
    if wanted and name not in wanted:
        return
    scene = bpy.context.scene
    scene.camera = eye
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.filepath = str(output / f"{direction}_{name}.png")
    bpy.ops.render.render(write_still=True)
    print("SHOT", name, flush=True)


kitchen = run("kitchen.py", "unused")
for ob in kitchen:
    if ob.type == "LIGHT":
        bpy.data.objects.remove(ob)
    else:
        assign(ob, KITCHEN, "plastic", style["recolour"])

# Cupboards close the two sides that kitchen.py leaves open.
wall = "#7f9a86" if direction == "workshop" else "#3d4f73" if direction == "night" else "#ff8f6b"
for i in range(9):
    for at, turn in (((41, -30 + i * 8.5, 9), math.pi / 2), ((-30 + i * 8.5, -33, 9), 0)):
        door = lib.box(at, (8.1, 0.8, 18), wall, 0.25, (0, 0, turn))
        knob = lib.ball((at[0] - (0.8 if turn else 0), at[1] + (0 if turn else 0.8), 9), 0.55, "#f2b632")
        assign(door, {}, "lacquer", {})
        assign(knob, KART, "metal", {})

# Where the ten karts are, along the road and across it.
PLACES = [(0.60, 1.2), (0.545, -1.7), (0.49, 1.5), (0.435, -0.4), (0.385, 2.3), (0.335, -2.2), (0.28, 0.9),
          (0.19, -1.6), (0.14, 1.8), (0.08, -0.6)]
karts = []
for i, (t, offset) in enumerate(PLACES):
    parts = run("kart.py", "unused", str(i + 1), PLAYERS[i], ACCENTS[i])
    x, y, a = on_road(t, offset)
    empty = bpy.data.objects.new(f"kart{i + 1}", None)
    bpy.context.collection.objects.link(empty)
    empty.location, empty.rotation_euler = (x, y, 0.07), (0, 0, -a)
    for part in parts:
        assign(part, KART, "lacquer", {})
        part.parent = empty
        if part.name.startswith("wheel_front") and 0.3 < t < 0.62:
            part.rotation_euler[2] = -0.22
    if style["lamps"]:
        lamp = light("headlight", "SPOT", (0, 1.5, 0.6), 420, (1.0, 0.85, 0.6), spot_size=1.0,
                     spot_blend=0.8, shadow_soft_size=0.1)
        lamp.rotation_euler = (math.radians(82), 0, 0)
        lamp.parent = empty
    karts.append((x, y, a))

if style["lamps"]:
    bulb, tree, shader = principled("bulb")
    shader.inputs["Emission Color"].default_value = (1.0, 0.55, 0.2, 1)
    shader.inputs["Emission Strength"].default_value = 26
    for side in (-1, 1):
        for i in range(30):
            x, y, _ = on_road((i + 0.5) / 30, side * 5.6)
            ob = lib.ball((x, y, 1.15 + 0.2 * math.sin(i * 1.7)), 0.17, "#ffffff", segments=12, rings=8)
            ob.data.materials.clear()
            ob.data.materials.append(bulb)
    for at, target, energy in (((-9, 30, 17), (-3, 18, 0), 5200), ((30, 26, 16), (22, 16, 0), 4200),
                               ((-12, -27, 14), (0, -18, 0), 4200)):
        aim(light("lamp", "SPOT", at, energy, (1.0, 0.62, 0.3), spot_size=1.5, spot_blend=0.9,
                  shadow_soft_size=0.8), target)

scene = bpy.context.scene
world = next(n for n in scene.world.node_tree.nodes if n.type == "BACKGROUND")
world.inputs["Color"].default_value = (*style["sky"][0], 1)
world.inputs["Strength"].default_value = style["sky"][1]
strength, softness, tint, turn = style["sun"]
sun = light("sun", "SUN", (0, 0, 40), strength, tint, angle=softness)
sun.rotation_euler = [math.radians(d) for d in turn]

scene.render.engine = "CYCLES"
cycles = bpy.context.preferences.addons["cycles"].preferences
cycles.compute_device_type = "CUDA"
cycles.get_devices()
if any(device.type == "CUDA" for device in cycles.devices):
    for device in cycles.devices:
        device.use = device.type == "CUDA"
    scene.cycles.device = "GPU"
print("DEVICE", scene.cycles.device, flush=True)
scene.cycles.samples = samples
scene.cycles.use_denoising = True
scene.cycles.max_bounces = 5
scene.render.use_persistent_data = True
if style["look"]:
    scene.view_settings.view_transform, scene.view_settings.look = "AgX", style["look"]
else:
    scene.view_settings.view_transform = "Standard"
scene.view_settings.exposure = style["exposure"]


def chase(index, field):
    """The camera of apps/game/src/views.rs."""
    x, y, a = karts[index]
    fx, fy = math.sin(a), math.cos(a)
    return camera((x - 5.4 * fx, y - 5.4 * fy, 2.57), (x + 4 * fx, y + 4 * fy, 0.67), field)


x, y, a = karts[6]
render("hero", camera((x + 3.0, y + 4.1, 1.9), (x, y - 0.1, 0.72), 0.86, False, focus=5.0), (1280, 800))
render("turn", chase(6, 1.05), (1280, 720))
for i in range(10):
    render(f"v{i + 1}", chase(i, 1.05), (480, 360))

if direction == "workshop" and (not wanted or "swatches" in wanted):
    for ob in list(bpy.data.objects):
        if ob is not sun:
            bpy.data.objects.remove(ob)
    SWATCHES = [("wood", "#b57c48"), ("felt", "#35525a"), ("lacquer", "#d9482f"), ("ceramic", "#e8dfc9"),
                ("card", "#c99a62"), ("sugar", "#f6efdf"), ("metal", "#f2b632"), ("rubber", "#2c2a33")]
    for i, (kind, code) in enumerate(SWATCHES):
        at = (i * 3.2, 0, 0)
        assign(lib.box((at[0], at[1], -0.2), (2.9, 2.9, 0.4), code, 0.08), {}, kind, {})
        assign(lib.ball((at[0], at[1], 0.85), 0.85, code, segments=48, rings=32), {}, kind, {})
    eye = camera((11.2, -20, 20), (11.2, 0, 0.3), 0.86, False)
    eye.data.type, eye.data.ortho_scale = "ORTHO", 25.6
    render("swatches", eye, (1920, 270))

def wrap(ob):
    """Turns the grain of long round pieces of wood around them, in metres. The third number tells
    that a corner has such coordinates."""
    mesh = ob.data
    slots = np.empty(len(mesh.polygons), dtype=np.int32)
    mesh.polygons.foreach_get("material_index", slots)
    if any(mesh.materials[slot].name != "wood" for slot in set(slots.tolist())):
        return
    loops = len(mesh.loops)
    corners = np.empty(loops, dtype=np.int32)
    mesh.loops.foreach_get("vertex_index", corners)
    points = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
    mesh.vertices.foreach_get("co", points)
    world = np.array(ob.matrix_world)
    points = points.reshape(-1, 3) @ world[:3, :3].T + world[:3, 3]
    starts, sizes = (np.empty(len(mesh.polygons), dtype=np.int32) for _ in range(2))
    mesh.polygons.foreach_get("loop_start", starts)
    mesh.polygons.foreach_get("loop_total", sizes)
    normals = np.empty(loops * 3, dtype=np.float32)
    mesh.corner_normals.foreach_get("vector", normals)
    faces = np.empty(len(mesh.polygons) * 3, dtype=np.float32)
    mesh.polygons.foreach_get("normal", faces)
    areas = np.empty(len(mesh.polygons), dtype=np.float32)
    mesh.polygons.foreach_get("area", areas)
    bend = (normals.reshape(-1, 3) * np.repeat(faces.reshape(-1, 3), sizes, axis=0)).sum(axis=1)
    is_round = np.minimum.reduceat(bend, starts) < 0.999
    if areas[is_round].sum() < 0.5 * areas.sum():
        return
    middle = (points.min(axis=0) + points.max(axis=0)) / 2
    _, spread, ways = np.linalg.svd(points - points.mean(axis=0), full_matrices=False)
    if spread[0] < 1.15 * spread[1]:
        return
    length = ways[0]
    side = np.cross(length, (0, 0, 1) if abs(length[2]) < 0.9 else (0, 1, 0))
    side /= np.linalg.norm(side)
    up = np.cross(side, length)
    up *= np.sign(up[2]) or 1
    from_middle = points - middle
    # Half a turn away from the top, so that the seam is below.
    angle = np.arctan2(from_middle @ side, from_middle @ up)[corners]
    away = np.hypot(from_middle @ side, from_middle @ up)
    first = np.repeat(angle[starts], sizes)
    angle += 2 * np.pi * np.round((first - angle) / (2 * np.pi))
    turned = np.column_stack((angle * away.max(), (from_middle @ length)[corners], np.ones(loops)))
    layer = mesh.attributes.new("turned", "FLOAT_VECTOR", "CORNER")
    layer.data.foreach_set("vector", turned.astype(np.float32).ravel())


if "export" in wanted:
    # The whole scene in one file for apps/game/examples/kitchen.rs. Each material keeps its name,
    # the first coordinates are metres, and the second hold how open a point is and its fixed lamps.
    for ob in [ob for ob in bpy.data.objects if ob.type == "MESH"]:
        bpy.context.view_layer.objects.active = ob
        ob.data = ob.data.copy() if ob.data.users > 1 else ob.data
    bpy.ops.object.select_all(action="DESELECT")
    # Each piece has a grain of its own.
    room = next(ob for ob in bpy.data.objects if ob.name == "kitchen")
    room.select_set(True)
    bpy.context.view_layer.objects.active = room
    bpy.ops.mesh.separate(type="LOOSE")
    bpy.ops.object.select_all(action="DESELECT")
    parts = [ob for ob in bpy.data.objects if ob.type == "MESH"]
    if style["lamps"]:
        for ob in parts:
            if lib.BASE in ob.data.color_attributes and ob.data.materials[0].name == "bulb":
                lib_colour = ob.data.color_attributes[lib.BASE]
                lib_colour.data.foreach_set("color", [5.0, 2.1, 0.5, 1.0] * len(ob.data.loops))
    for ob in parts:
        wrap(ob)
        ob.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
    bpy.ops.object.join()
    whole = bpy.context.object
    whole.name = "scene"
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    mesh = whole.data
    loops = len(mesh.loops)
    corners = np.empty(loops, dtype=np.int32)
    mesh.loops.foreach_get("vertex_index", corners)
    normals = np.empty(loops * 3, dtype=np.float32)
    mesh.corner_normals.foreach_get("vector", normals)
    smooth = np.column_stack((corners, np.round(normals.reshape(-1, 3), 1)))
    _, smooth = np.unique(smooth, axis=0, return_inverse=True)
    smooth = smooth.ravel()

    def baked(kind, **settings):
        layer = mesh.color_attributes.new("light", "FLOAT_COLOR", "CORNER")
        mesh.color_attributes.active_color = layer
        scene.render.bake.target = "VERTEX_COLORS"
        bpy.ops.object.bake(type=kind, **settings)
        values = np.empty(loops * 4, dtype=np.float32)
        layer.data.foreach_get("color", values)
        mesh.color_attributes.remove(layer)
        # Each face is baked alone, and its edges would show on round shapes.
        total = np.bincount(smooth, values.reshape(-1, 4)[:, 0])
        return (total / np.bincount(smooth))[smooth].astype(np.float32)

    scene.cycles.samples = samples
    opening = baked("AO")
    lamps = np.zeros(loops, dtype=np.float32)
    if style["lamps"]:
        world.inputs["Strength"].default_value = 0
        for ob in bpy.data.objects:
            if ob.type == "LIGHT" and not ob.name.startswith("lamp"):
                ob.hide_render = True
        lamps = np.minimum(baked("DIFFUSE", pass_filter={"DIRECT", "INDIRECT"}), 6)

    points = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
    mesh.vertices.foreach_get("co", points)
    points = points.reshape(-1, 3)[corners]
    faces = np.empty(len(mesh.polygons) * 3, dtype=np.float32)
    mesh.polygons.foreach_get("normal", faces)
    sizes = np.empty(len(mesh.polygons), dtype=np.int32)
    mesh.polygons.foreach_get("loop_total", sizes)
    axis = np.repeat(np.abs(faces.reshape(-1, 3)).argmax(axis=1), sizes)
    across = np.where(axis == 0, points[:, 1], points[:, 0])
    along = np.where(axis == 2, points[:, 1], points[:, 2])
    if "turned" in mesh.attributes:
        turned = np.empty(loops * 3, dtype=np.float32)
        mesh.attributes["turned"].data.foreach_get("vector", turned)
        turned = turned.reshape(-1, 3)
        across = np.where(turned[:, 2] > 0.5, turned[:, 0], across)
        along = np.where(turned[:, 2] > 0.5, turned[:, 1], along)
        mesh.attributes.remove(mesh.attributes["turned"])
    while mesh.uv_layers:
        mesh.uv_layers.remove(mesh.uv_layers[0])
    # The format turns the second coordinate over.
    for name, u, v in (("metres", across, along), ("light", opening, 1 - lamps)):
        mesh.uv_layers.new(name=name).data.foreach_set("uv", np.stack((u, v), axis=1).ravel())
    mesh.color_attributes.active_color = mesh.color_attributes[lib.BASE]
    mesh.color_attributes.render_color_index = mesh.color_attributes.active_color_index
    for ob in list(bpy.data.objects):
        if ob.type in ("LIGHT", "CAMERA"):
            bpy.data.objects.remove(ob)
    bpy.ops.export_scene.gltf(filepath=str(output / f"{direction}.glb"), export_format="GLB",
                              export_vertex_color="ACTIVE", export_yup=True)
