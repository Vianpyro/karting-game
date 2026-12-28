"""blender -b --python-exit-code 1 --python build.py -- OUTPUT

Writes every kart, driver, race number and leaf of the clocks in one glTF file. `apps/game/build.rs` checks it.
"""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))

import bpy
import numpy as np

import drivers
import karts
from parts import DARK, leaves
from shapes import COLOUR, SHADE, join, text

SAMPLES = 32
# What the darkest corner keeps of its colour.
DARKEST = 0.35


def shade(ob, meshes):
    """Darkens the creases of an object, alone because its parts move."""
    for other in meshes:
        other.hide_render = other is not ob
    attributes = ob.data.color_attributes
    baked = attributes.new(SHADE, "FLOAT_COLOR", "CORNER")
    attributes.active_color = baked
    bpy.ops.object.select_all(action="DESELECT")
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.bake(type="AO")

    light, colours = (np.empty(len(ob.data.loops) * 4, np.float32) for _ in range(2))
    attributes[SHADE].data.foreach_get("color", light)
    attributes[COLOUR].data.foreach_get("color", colours)
    colours = colours.reshape(-1, 4)
    colours[:, :3] *= DARKEST + (1 - DARKEST) * light.reshape(-1, 4)[:, :1].clip(0, 1)
    attributes[COLOUR].data.foreach_set("color", colours.ravel())
    attributes.remove(attributes[SHADE])
    attributes.active_color = attributes[COLOUR]
    attributes.render_color_index = 0


bpy.ops.wm.read_factory_settings(use_empty=True)
for kart in karts.KARTS:
    kart()
drivers.build()
leaves()
for number in range(1, 11):
    join(f"number/{number}", [text(str(number), 1.4, DARK, 0.05)])

scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = SAMPLES
scene.render.bake.target = "VERTEX_COLORS"
shapes = [ob for ob in bpy.data.objects if ob.type == "MESH"]
for ob in shapes:
    shade(ob, shapes)
    ob.data.calc_loop_triangles()
    print(f"{ob.name}: {len(ob.data.loop_triangles)} triangles")

output = pathlib.Path(sys.argv[sys.argv.index("--") + 1]).resolve()
output.parent.mkdir(parents=True, exist_ok=True)
bpy.ops.export_scene.gltf(
    filepath=str(output),
    export_format="GLB",
    export_vertex_color="ACTIVE",
    export_yup=True,
    export_animations=False,
)
