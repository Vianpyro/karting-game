"""Shape and baking helpers for the model spike. One Blender unit is one game unit."""

import math

import bpy
import numpy as np

BASE = "Base"
BAKED = "Baked"


def srgb(code):
    channels = [int(code[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]
    return (*linear, 1.0)


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    material = bpy.data.materials.new("paint")
    material.use_nodes = True
    nodes = material.node_tree.nodes
    source = nodes.new("ShaderNodeAttribute")
    source.attribute_name = BASE
    shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
    shader.inputs["Roughness"].default_value = 0.6
    material.node_tree.links.new(source.outputs["Color"], shader.inputs["Base Color"])


def paint(ob, color):
    """Colour every face, or each face through a function of its centre."""
    mesh = ob.data
    layer = mesh.color_attributes.new(BASE, "FLOAT_COLOR", "CORNER")
    values = np.empty((len(mesh.loops), 4), dtype=np.float32)
    for face in mesh.polygons:
        chosen = color(face.center) if callable(color) else color
        values[face.loop_start : face.loop_start + face.loop_total] = srgb(chosen)
    layer.data.foreach_set("color", values.ravel())
    mesh.materials.clear()
    mesh.materials.append(bpy.data.materials["paint"])
    return ob


def _activate(ob):
    bpy.ops.object.select_all(action="DESELECT")
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob


def finish(ob, color, bevel=0.0, segments=2, angle=35):
    _activate(ob)
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel:
        modifier = ob.modifiers.new("bevel", "BEVEL")
        modifier.width = bevel
        modifier.segments = segments
        modifier.limit_method = "ANGLE"
        modifier.angle_limit = math.radians(40)
        bpy.ops.object.modifier_apply(modifier=modifier.name)
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(angle))
    return paint(ob, color)


def box(at, size, color, bevel=0.05, turn=(0, 0, 0), segments=2):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=turn)
    ob = bpy.context.object
    ob.scale = size
    return finish(ob, color, bevel, segments)


def wedge(at, size, color, front, bevel=0.05, turn=(0, 0, 0)):
    """A box whose +Y face is scaled by `front` (width, height), its floor kept level."""
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=turn)
    ob = bpy.context.object
    for v in ob.data.vertices:
        if v.co.y > 0:
            v.co.x *= front[0]
            v.co.z = -0.5 + (v.co.z + 0.5) * front[1]
    ob.scale = size
    return finish(ob, color, bevel)


def tube(at, radius, depth, color, turn=(0, 0, 0), sides=20, bevel=0.0, tip=None):
    bpy.ops.mesh.primitive_cone_add(
        vertices=sides,
        radius1=radius,
        radius2=radius if tip is None else tip,
        depth=depth,
        location=at,
        rotation=turn,
    )
    return finish(bpy.context.object, color, bevel)


def ball(at, radius, color, scale=(1, 1, 1), segments=20, rings=12, turn=(0, 0, 0)):
    bpy.ops.mesh.primitive_uv_sphere_add(
        segments=segments, ring_count=rings, radius=radius, location=at, rotation=turn
    )
    ob = bpy.context.object
    ob.scale = scale
    return finish(ob, color, angle=80)


def ring(at, major, minor, color, turn=(0, 0, 0), segments=20, sides=8):
    bpy.ops.mesh.primitive_torus_add(
        major_radius=major,
        minor_radius=minor,
        major_segments=segments,
        minor_segments=sides,
        location=at,
        rotation=turn,
    )
    return finish(bpy.context.object, color, angle=80)


def rod(start, end, radius, color, sides=10, steps=1):
    """Light is baked per vertex, so a long rod needs `steps` along its length."""
    ax, ay, az = start
    bx, by, bz = end
    d = (bx - ax, by - ay, bz - az)
    length = math.sqrt(sum(c * c for c in d))
    turn = (0, math.acos(d[2] / length), math.atan2(d[1], d[0]))
    side = [(radius, length * i / steps) for i in range(steps + 1)]
    return lathe([(0, 0), *side, (0, length)], color, start, sides, turn)


def mesh(name, vertices, faces, color, at=(0, 0, 0), turn=(0, 0, 0), angle=35):
    data = bpy.data.meshes.new(name)
    data.from_pydata(vertices, [], faces)
    ob = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(ob)
    ob.location, ob.rotation_euler = at, turn
    _activate(ob)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    return finish(ob, color, angle=angle)


def lathe(profile, color, at=(0, 0, 0), sides=28, turn=(0, 0, 0)):
    """Revolve (radius, height) points around Z. Radius 0 closes an end."""
    vertices, rows = [], []
    for r, z in profile:
        if r == 0:
            rows.append([len(vertices)] * sides)
            vertices.append((0, 0, z))
        else:
            rows.append(list(range(len(vertices), len(vertices) + sides)))
            vertices += [
                (r * math.cos(math.tau * i / sides), r * math.sin(math.tau * i / sides), z)
                for i in range(sides)
            ]
    faces = []
    for low, high in zip(rows, rows[1:]):
        for i in range(sides):
            j = (i + 1) % sides
            face = list(dict.fromkeys((low[i], low[j], high[j], high[i])))
            if len(face) > 2:
                faces.append(face)
    return mesh("lathe", vertices, faces, color, at, turn, angle=40)


def text(body, at, size, color, turn=(0, 0, 0), depth=0.03):
    bpy.ops.object.text_add(location=at, rotation=turn)
    ob = bpy.context.object
    ob.data.body = body
    ob.data.size = size
    ob.data.extrude = depth
    ob.data.resolution_u = 3
    ob.data.align_x, ob.data.align_y = "CENTER", "CENTER"
    bpy.ops.object.convert(target="MESH")
    return paint(bpy.context.object, color)


def join(name, parts, origin=(0, 0, 0)):
    bpy.ops.object.select_all(action="DESELECT")
    for part in parts:
        part.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    ob = bpy.context.object
    bpy.context.scene.cursor.location = origin
    bpy.ops.object.origin_set(type="ORIGIN_CURSOR")
    ob.name = ob.data.name = name
    return ob


def triangles():
    total = 0
    for ob in bpy.data.objects:
        if ob.type == "MESH":
            ob.data.calc_loop_triangles()
            total += len(ob.data.loop_triangles)
    return total


def bake(kind, samples):
    """`light` stores lit colours for scenery, `occlusion` darkens creases of moving models."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = samples
    scene.render.bake.target = "VERTEX_COLORS"
    meshes = [ob for ob in bpy.data.objects if ob.type == "MESH"]
    bpy.ops.object.select_all(action="DESELECT")
    for ob in meshes:
        layer = ob.data.color_attributes.new(BAKED, "FLOAT_COLOR", "CORNER")
        ob.data.color_attributes.active_color = layer
        ob.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    match kind:
        case "light":
            bpy.ops.object.bake(type="DIFFUSE", pass_filter={"DIRECT", "INDIRECT", "COLOR"})
        case "occlusion":
            bpy.ops.object.bake(type="AO")
        case _:
            raise ValueError(kind)

    done = bpy.data.materials.new("scenery" if kind == "light" else "toy")
    for ob in meshes:
        attributes = ob.data.color_attributes
        baked = np.empty(len(ob.data.loops) * 4, dtype=np.float32)
        attributes[BAKED].data.foreach_get("color", baked)
        baked = baked.reshape(-1, 4)
        if kind == "occlusion":
            base = np.empty(len(ob.data.loops) * 4, dtype=np.float32)
            attributes[BASE].data.foreach_get("color", base)
            baked = base.reshape(-1, 4) * (0.35 + 0.65 * baked[:, :1])
        baked = np.clip(baked, 0, 1)
        baked[:, 3] = 1
        attributes[BAKED].data.foreach_set("color", baked.ravel())
        attributes.remove(attributes[BASE])
        attributes.active_color = attributes[BAKED]
        attributes.render_color_index = 0
        ob.data.materials.clear()
        ob.data.materials.append(done)


def export(path):
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        export_vertex_color="ACTIVE",
        export_texcoords=False,
        export_yup=True,
        use_mesh_edges=False,
    )
