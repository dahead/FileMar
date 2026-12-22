"""Makes the office's tape measure: blender -b --factory-startup -P tape_measure.py -- <out.glb>

x to the right, z up, the user at -y; the tape comes out to the left at the foot."""
import bpy, math, sys

W, R, D = 0.072, 0.036, 0.017           # width, radius of the round top, half the depth
MID = 0.031                             # height of the round top's middle

def material(name, color, metal, rough):
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = metal
    b.inputs["Roughness"].default_value = rough
    return m

bpy.ops.wm.read_factory_settings(use_empty=True)
STEEL = material("steel", (0.62, 0.63, 0.65), 0.35, 0.34)
RIB = material("rib", (0.34, 0.35, 0.37), 0.35, 0.42)
DARK = material("dark", (0.02, 0.02, 0.022), 0.0, 0.6)
YELLOW = material("yellow", (0.86, 0.58, 0.03), 0.0, 0.42)

def outline(inset):
    r = R - inset
    pts = [(-r, inset), (r, inset)]
    pts += [(r * math.cos(a), MID + r * math.sin(a)) for a in (i * math.pi / 40 for i in range(41))]
    return pts

def solid(name, pts, y0, y1, mat, bevel):
    n = len(pts)
    verts = [(x, y0, z) for x, z in pts] + [(x, y1, z) for x, z in pts]
    faces = [tuple(range(n)), tuple(reversed(range(n, 2 * n)))]
    faces += [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)]
    mesh = bpy.data.meshes.new(name); mesh.from_pydata(verts, [], faces); mesh.validate()
    ob = bpy.data.objects.new(name, mesh); bpy.context.collection.objects.link(ob)
    return finish(ob, mat, bevel)

def finish(ob, mat, bevel):
    ob.data.materials.append(mat)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.select_all(action="DESELECT"); ob.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False); bpy.ops.object.mode_set(mode="OBJECT")
    if bevel:
        m = ob.modifiers.new("bevel", "BEVEL"); m.width = bevel; m.segments = 3; m.limit_method = "ANGLE"
        bpy.ops.object.modifier_apply(modifier="bevel")
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(35))
    return ob

def box(name, size, at, mat, bevel=0.0, turn=0.0):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=(0, turn, 0))
    ob = bpy.context.object; ob.name = name; ob.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return finish(ob, mat, bevel)

def join(name, obs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in obs: o.select_set(True)
    bpy.context.view_layer.objects.active = obs[0]; bpy.ops.object.join(); obs[0].name = name

solid("case", outline(0.0012), -D, D, STEEL, 0.0022)
solid("band", outline(0.0), -D * 0.52, D * 0.52, DARK, 0.0008)

# Ribs over the round top's edges, left out where the window is.
ribs = []
for i in range(47):
    a = math.pi * (i + 0.5) / 47
    if abs(a - math.pi / 2) < 0.30: continue
    at = (R * math.cos(a), 0, MID + R * math.sin(a))
    ribs.append(box("rib", (0.0014, D * 1.62, 0.0011), at, RIB, 0.0, math.pi / 2 - a))
join("ribs", ribs)

# The window with the tape behind it.
box("window_frame", (0.0185, D * 1.36, 0.0026), (0, 0, MID + R - 0.0004), STEEL, 0.0008)
box("window_tape", (0.0145, D * 1.08, 0.0006), (0, 0, MID + R + 0.0009), YELLOW)
box("window_mark", (0.0009, D * 0.7, 0.0002), (0.003, D * 0.19, MID + R + 0.0013), DARK)
box("window_mark2", (0.0009, D * 0.45, 0.0002), (-0.003, D * 0.31, MID + R + 0.0013), DARK)

# The ring around the label at the front.
bpy.ops.mesh.primitive_torus_add(major_radius=0.0265, minor_radius=0.0011, major_segments=64, minor_segments=10,
                                 location=(0, -D, MID + 0.001), rotation=(math.pi / 2, 0, 0))
finish(bpy.context.object, STEEL, 0.0)

# The slide that locks the tape, at the side the tape comes out of, and the mouth below it.
slide = [box("slide", (0.0062, 0.0155, 0.017), (-R - 0.0012, 0, 0.0275), YELLOW, 0.0016)]
slide += [box("groove", (0.0012, 0.0135, 0.0011), (-R - 0.0044, 0, 0.0217 + 0.0029 * i), YELLOW, 0.0004) for i in range(5)]
join("slide", slide)
box("mouth", (0.0016, 0.0225, 0.0062), (-R + 0.0002, 0, 0.0052), DARK, 0.0004)
box("foot", (0.058, D * 1.5, 0.0012), (0.002, 0, 0.0006), DARK)

bpy.ops.export_scene.gltf(filepath=sys.argv[sys.argv.index("--") + 1], export_format="GLB", export_yup=True,
                          export_apply=True, export_texcoords=True, export_animations=False)
