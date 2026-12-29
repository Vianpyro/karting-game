"""Shapes that the toys are made of. One Blender unit is one metre of the game, and toys face +Y."""

import math
from typing import NamedTuple

import bmesh
import bpy
import numpy as np

COLOUR, METRES, SHADE = "colour", "metres", "shade"


class Coat(NamedTuple):
    colour: str
    matter: str
    # `fixed`, or what the game replaces the colour with.
    role: str = "fixed"

    def of(self, matter):
        return self._replace(matter=matter)


def srgb(code):
    channels = [int(code[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]
    return (*linear, 1.0)


def _activate(ob):
    bpy.ops.object.select_all(action="DESELECT")
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob


def _finish(ob, coat, bevel=0.0, segments=None, angle=35):
    _activate(ob)
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel:
        modifier = ob.modifiers.new("bevel", "BEVEL")
        modifier.width = bevel
        modifier.segments = segments or (2 if bevel >= 0.05 else 1)
        modifier.limit_method = "ANGLE"
        modifier.angle_limit = math.radians(40)
        bpy.ops.object.modifier_apply(modifier=modifier.name)
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(angle))
    _coat(ob.data, coat)
    return ob


def _coat(mesh, coat):
    colours = mesh.color_attributes.new(COLOUR, "FLOAT_COLOR", "CORNER")
    colours.data.foreach_set("color", np.tile(np.array(srgb(coat.colour), np.float32), len(mesh.loops)))
    name = f"{coat.role}:{coat.matter}"
    mesh.materials.clear()
    mesh.materials.append(bpy.data.materials.get(name) or bpy.data.materials.new(name))

    # Where each corner is on the surface, in metres, with the fibres along the piece.
    while mesh.uv_layers:
        mesh.uv_layers.remove(mesh.uv_layers[0])
    points = np.array([v.co for v in mesh.vertices])
    extent = np.ptp(points, axis=0)
    on = mesh.uv_layers.new(name=METRES).data
    for face in mesh.polygons:
        through = int(np.argmax(np.abs(face.normal)))
        across, along = sorted((axis for axis in range(3) if axis != through), key=lambda axis: extent[axis])
        for loop in face.loop_indices:
            at = points[mesh.loops[loop].vertex_index]
            on[loop].uv = (at[across], at[along])


def box(at, size, coat, bevel=0.05, turn=(0, 0, 0), segments=None):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=turn)
    ob = bpy.context.object
    ob.scale = size
    return _finish(ob, coat, bevel, segments)


def wedge(at, size, coat, front, bevel=0.05):
    """A box whose +Y face is scaled by `front` (width, height), its floor kept level."""
    bpy.ops.mesh.primitive_cube_add(size=1, location=at)
    ob = bpy.context.object
    for v in ob.data.vertices:
        if v.co.y > 0:
            v.co.x *= front[0]
            v.co.z = -0.5 + (v.co.z + 0.5) * front[1]
    ob.scale = size
    return _finish(ob, coat, bevel)


def tube(at, radius, depth, coat, turn=(0, 0, 0), sides=20, bevel=0.0, tip=None):
    bpy.ops.mesh.primitive_cone_add(
        vertices=sides,
        radius1=radius,
        radius2=radius if tip is None else tip,
        depth=depth,
        location=at,
        rotation=turn,
    )
    return _finish(bpy.context.object, coat, bevel)


def ball(at, radius, coat, scale=(1, 1, 1), segments=20, rings=12, turn=(0, 0, 0)):
    bpy.ops.mesh.primitive_uv_sphere_add(
        segments=segments, ring_count=rings, radius=radius, location=at, rotation=turn
    )
    ob = bpy.context.object
    ob.scale = scale
    return _finish(ob, coat, angle=80)


def ring(at, major, minor, coat, turn=(0, 0, 0), segments=20, sides=8, scale=(1, 1, 1)):
    bpy.ops.mesh.primitive_torus_add(
        major_radius=major,
        minor_radius=minor,
        major_segments=segments,
        minor_segments=sides,
        location=at,
        rotation=turn,
    )
    ob = bpy.context.object
    ob.scale = scale
    return _finish(ob, coat, angle=80)


def rod(start, end, radius, coat, sides=8, steps=1):
    """Shade is worked out at the corners, so a long rod needs `steps` along its length."""
    way = [b - a for a, b in zip(start, end)]
    length = math.hypot(*way)
    turn = (0, math.acos(way[2] / length), math.atan2(way[1], way[0]))
    side = [(radius, length * i / steps) for i in range(steps + 1)]
    return lathe([(0, 0), *side, (0, length)], coat, start, sides, turn)


def mesh(vertices, faces, coat, at=(0, 0, 0), turn=(0, 0, 0), angle=35):
    data = bpy.data.meshes.new("mesh")
    data.from_pydata(vertices, [], faces)
    ob = bpy.data.objects.new("mesh", data)
    bpy.context.collection.objects.link(ob)
    ob.location, ob.rotation_euler = at, turn
    _activate(ob)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    return _finish(ob, coat, angle=angle)


def lathe(profile, coat, at=(0, 0, 0), sides=28, turn=(0, 0, 0)):
    """Revolves (radius, height) points around Z. A radius of 0 closes an end."""
    vertices, rows = [], []
    for r, z in profile:
        if r == 0:
            rows.append([len(vertices)] * sides)
            vertices.append((0, 0, z))
        else:
            rows.append(list(range(len(vertices), len(vertices) + sides)))
            vertices += [
                (r * math.cos(math.tau * i / sides), r * math.sin(math.tau * i / sides), z) for i in range(sides)
            ]
    faces = []
    for low, high in zip(rows, rows[1:]):
        for i in range(sides):
            j = (i + 1) % sides
            face = list(dict.fromkeys((low[i], low[j], high[j], high[i])))
            if len(face) > 2:
                faces.append(face)
    return mesh(vertices, faces, coat, at, turn, angle=40)


def text(body, size, coat, depth):
    """Lies flat around the origin, read from above with its top towards +Y."""
    bpy.ops.object.text_add()
    ob = bpy.context.object
    ob.data.body, ob.data.size, ob.data.extrude, ob.data.resolution_u = body, size, depth, 2
    ob.data.align_x, ob.data.align_y = "CENTER", "CENTER"
    bpy.ops.object.convert(target="MESH")
    return _finish(bpy.context.object, coat)


def cut(ob, side):
    """Keeps the half of a shape towards +Y, or towards -Y when `side` is negative."""
    whole = bmesh.new()
    whole.from_mesh(ob.data)
    everything = [*whole.verts, *whole.edges, *whole.faces]
    bmesh.ops.bisect_plane(whole, geom=everything, plane_co=(0, 0, 0), plane_no=(0, side, 0), clear_inner=True)
    whole.to_mesh(ob.data)
    whole.free()
    return ob


def around(sides=24):
    """A whole outline for `loft`."""
    return _arc(0, math.tau, sides)[:-1]


def over(sides=14):
    """The upper half of an outline, closed below."""
    return _arc(0, math.pi, sides)


def shell(start, end, thickness, sides=14):
    """An outline that is open like a gutter, from one angle to another."""
    outer = _arc(start, end, sides)
    return outer + [(u * (1 - thickness), v * (1 - thickness)) for u, v in reversed(outer)]


def _arc(start, end, sides):
    angles = [start + (end - start) * i / sides for i in range(sides + 1)]
    return [(math.cos(a), math.sin(a)) for a in angles]


def loft(sections, coat, outline, turn=(0, 0, 0), at=(0, 0, 0)):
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
    return mesh(vertices, faces, coat, at, turn, 50)


def tray(back, front, coat, wall=0.05):
    """An open box from `back` to `front`, each (y, half width, bottom, top)."""
    vertices = []
    for inset, is_floor in ((0, True), (0, False), (wall, False), (wall, True)):
        for (y, half, bottom, top), inwards in ((back, 1), (front, -1)):
            z = bottom + inset if is_floor else top
            sides = (-1, 1) if inwards > 0 else (1, -1)
            vertices += [(side * (half - inset), y + inwards * inset, z) for side in sides]
    faces = [(0, 1, 2, 3), (12, 13, 14, 15)]
    faces += [
        (row + i, row + (i + 1) % 4, row + 4 + (i + 1) % 4, row + 4 + i) for row in (0, 4, 8) for i in range(4)
    ]
    return mesh(vertices, faces, coat, angle=30)


def join(name, pieces, origin=(0, 0, 0)):
    """One object out of all the pieces, that turns around `origin`."""
    bpy.ops.object.select_all(action="DESELECT")
    for piece in pieces:
        piece.select_set(True)
    bpy.context.view_layer.objects.active = pieces[0]
    bpy.ops.object.join()
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    ob = bpy.context.object
    bpy.context.scene.cursor.location = origin
    bpy.ops.object.origin_set(type="ORIGIN_CURSOR")
    ob.name = ob.data.name = name
    return ob


def anchor(name, at, turn=(0, 0, 0), size=1.0):
    """A place without a shape, for what the game puts there."""
    ob = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(ob)
    ob.location, ob.rotation_euler, ob.scale = at, turn, (size, size, size)
    return ob
