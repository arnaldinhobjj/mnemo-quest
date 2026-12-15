"""Builds the memory palace's furniture and the things that sit on top of it in Blender.

Run it with Blender's Python (`pip install bpy`, or `blender -b -P` with the same arguments):

    python scripts/blender/build_palace_items.py [--only NAME] [--blend]

It reads the design sheet next to it (`palace_items.json`: every piece as a list of
sub-shapes with sizes and colours, in the app's units, Y up, front +Z) and writes

* `crates/mnemo-3d/assets/palace/<kind>_<name>.glb`: the piece at three levels of detail,
  as the mesh nodes `lod0` (close), `lod1` and `lod2` (far away), one material per colour;
* `crates/mnemo-3d/assets/palace/manifest.json`: what the app needs to know about each
  piece (its top surface, footprint and height) and its triangle counts;
* with `--blend`, `scripts/blender/palace_items.blend`: every piece on a grid, to open and
  edit by hand. A piece edited there is exported again with File > Export > glTF, keeping
  the three node names.

How detail is spent: a round shape gets as many segments as its size on the finished piece
deserves (a knob gets 8, a table top's edge 20), profiles and paths lose the points that
don't change their outline, and each further level halves the segments, drops the bevels
and, at the last one, the details too small to see from across a room.
"""

import json
import math
import os
import sys

import bpy  # isort: skip (bmesh and mathutils only load after it)
import bmesh
from mathutils import Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SHEET = os.path.join(HERE, "palace_items.json")
OUT = os.path.join(ROOT, "crates", "mnemo-3d", "assets", "palace")
LODS = 3

# Segments around a round shape of radius r: SEGMENTS[lod] * sqrt(r), within these bounds.
SEGMENTS = [(14.0, 12, 36), (6.5, 6, 16), (3.6, 4, 8)]
# Corner steps of a rounded box, and whether its rims are chamfered.
CORNERS = [(5, True), (2, False), (1, False)]
# Profile and path points closer than this share of the shape's size to the line through
# their neighbours are dropped.
TOLERANCE = [0.004, 0.02, 0.06]
# Sub-shapes smaller than this share of the whole piece are left out.
LEAVE_OUT = [0.0, 0.0, 0.07]
# Edges sharper than this stay crisp. It grows with the level, so that a round shape with
# few segments left still shades as round.
SMOOTH_DEG = [35.0, 65.0, 80.0]


def segments(radius, lod, most=None):
    k, low, high = SEGMENTS[lod]
    n = int(round(k * math.sqrt(max(radius, 1e-4))))
    n = max(low, min(high, n))
    if most:
        n = min(n, max(low, most))
    return n


def simplify(points, tolerance, closed=False):
    """Douglas-Peucker: drops the points that don't change the line by more than `tolerance`."""
    if len(points) < 3:
        return list(points)

    def run(pts):
        if len(pts) < 3:
            return list(pts)
        a, b = pts[0], pts[-1]
        ab = b - a
        far, at = 0.0, 0
        for i in range(1, len(pts) - 1):
            p = pts[i]
            if ab.length < 1e-9:
                d = (p - a).length
            else:
                t = max(0.0, min(1.0, (p - a).dot(ab) / ab.length_squared))
                d = (p - (a + ab * t)).length
            if d > far:
                far, at = d, i
        if far <= tolerance:
            return [a, b]
        return run(pts[: at + 1])[:-1] + run(pts[at:])

    if closed:
        half = len(points) // 2
        return run(points[: half + 1])[:-1] + run(points[half:] + [points[0]])[:-1]
    return run(list(points))


# ---- shapes, in the app's frame (Y up) ---------------------------------------------------


def ring_faces(bm, a, b):
    """Quads (or triangles at a pole) between two rings of the same turn."""
    if len(a) == 1 and len(b) == 1:
        return
    n = max(len(a), len(b))
    for i in range(n):
        j = (i + 1) % n
        if len(a) == 1:
            bm.faces.new((a[0], b[j], b[i]))
        elif len(b) == 1:
            bm.faces.new((a[i], a[j], b[0]))
        else:
            bm.faces.new((a[i], a[j], b[j], b[i]))


def lathe(bm, profile, n, lod, size):
    pts = [Vector((max(p[0], 0.0), p[1])) for p in profile]
    pts = simplify(pts, TOLERANCE[lod] * size)
    rings = []
    for p in pts:
        if p.x < 1e-6:
            rings.append([bm.verts.new((0.0, p.y, 0.0))])
        else:
            rings.append(
                [
                    bm.verts.new(
                        (
                            p.x * math.cos(i * math.tau / n),
                            p.y,
                            p.x * math.sin(i * math.tau / n),
                        )
                    )
                    for i in range(n)
                ]
            )
    for a, b in zip(rings, rings[1:]):
        ring_faces(bm, a, b)
    # An open end (a profile that doesn't come back to the axis) is closed with a disc.
    for ring in (rings[0], rings[-1]):
        if len(ring) > 1:
            try:
                bm.faces.new(ring)
            except ValueError:
                pass


def rounded_rect(w, d, r, steps):
    hw, hd = w / 2, d / 2
    r = max(0.0, min(r, hw, hd))
    out = []
    for cx, cz, start in (
        (hw - r, hd - r, 0),
        (-hw + r, hd - r, 90),
        (-hw + r, -hd + r, 180),
        (hw - r, -hd + r, 270),
    ):
        for s in range(steps + 1):
            a = math.radians(start + 90 * s / max(steps, 1))
            p = Vector((cx + r * math.cos(a), cz + r * math.sin(a)))
            if not out or (out[-1] - p).length > 1e-5:
                out.append(p)
    if (out[0] - out[-1]).length < 1e-5:
        out.pop()
    return out


def loop(bm, outline, y):
    return [bm.verts.new((p.x, y, p.y)) for p in outline]


def rounded_box(bm, size, radius, lod, whole):
    sx, sy, sz = size
    r = max(0.0, min(radius, 0.5 * min(sx, sz) * 0.999))
    steps, chamfer = CORNERS[lod]
    # A corner too small to see on the finished piece is left square.
    if r < 0.012 * whole * (1, 2, 4)[lod]:
        box(bm, size)
        return
    h = sy / 2
    bevel = min(r * 0.5, sy * 0.25)
    outline = rounded_rect(sx, sz, r, steps)
    if chamfer and bevel > 0.01 * whole:
        inner = rounded_rect(sx - 2 * bevel, sz - 2 * bevel, max(r - bevel, 1e-3), steps)
        rings = [
            loop(bm, inner, -h),
            loop(bm, outline, -h + bevel),
            loop(bm, outline, h - bevel),
            loop(bm, inner, h),
        ]
    else:
        rings = [loop(bm, outline, -h), loop(bm, outline, h)]
    for a, b in zip(rings, rings[1:]):
        ring_faces(bm, a, b)
    bm.faces.new(rings[0])
    bm.faces.new(rings[-1])


def box(bm, size):
    made = bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=made["verts"])


def extrude(bm, outline, holes, height, lod, size):
    h = height / 2
    tolerance = TOLERANCE[lod] * size
    edges = []
    for pts in [outline] + list(holes):
        pts = simplify([Vector(p) for p in pts], tolerance, closed=True)
        if len(pts) < 3:
            continue
        verts = loop(bm, pts, -h)
        edges += [bm.edges.new((a, b)) for a, b in zip(verts, verts[1:] + verts[:1])]
    filled = bmesh.ops.triangle_fill(bm, edges=edges, use_beauty=True)
    faces = [g for g in filled["geom"] if isinstance(g, bmesh.types.BMFace)]
    bmesh.ops.dissolve_limit(
        bm, angle_limit=0.01, verts=list({v for f in faces for v in f.verts}),
        edges=list({e for f in faces for e in f.edges}),
    )
    faces = [f for f in bm.faces if all(abs(v.co.y + h) < 1e-6 for v in f.verts)]
    raised = bmesh.ops.extrude_face_region(bm, geom=faces)
    bmesh.ops.translate(
        bm,
        vec=(0.0, height, 0.0),
        verts=[g for g in raised["geom"] if isinstance(g, bmesh.types.BMVert)],
    )


def tube(bm, path, radius, sides, closed, lod, size, keep=False):
    pts = [Vector(p) for p in path]
    pts = [p for i, p in enumerate(pts) if i == 0 or (p - pts[i - 1]).length > 1e-6]
    if closed and len(pts) > 2 and (pts[0] - pts[-1]).length < 1e-6:
        pts.pop()
    if not keep:
        pts = simplify(
            pts, max(TOLERANCE[lod] * size, radius * (0.05, 0.2, 0.5)[lod]), closed
        )
    if len(pts) < 2:
        return
    closed = closed and len(pts) > 2
    n = segments(radius, lod, sides)
    count = len(pts)
    tangents = []
    for i in range(count):
        if closed:
            t = pts[(i + 1) % count] - pts[i - 1]
        else:
            t = pts[min(i + 1, count - 1)] - pts[max(i - 1, 0)]
        tangents.append(t.normalized())
    # A frame carried along the path without twisting.
    up = Vector((0, 1, 0)) if abs(tangents[0].y) < 0.9 else Vector((1, 0, 0))
    side = tangents[0].cross(up).normalized()
    rings = []
    for i in range(count):
        t = tangents[i]
        side = (side - t * side.dot(t)).normalized()
        other = t.cross(side)
        rings.append(
            [
                bm.verts.new(
                    pts[i]
                    + (side * math.cos(k * math.tau / n) + other * math.sin(k * math.tau / n))
                    * radius
                )
                for k in range(n)
            ]
        )
    for a, b in zip(rings, rings[1:]):
        ring_faces(bm, a, b)
    if closed:
        # Line the last ring up with the first before joining them.
        first, last = rings[0], rings[-1]
        shift = min(range(n), key=lambda s: (last[s].co - first[0].co).length)
        ring_faces(bm, last[shift:] + last[:shift], first)
    else:
        bm.faces.new(rings[0])
        bm.faces.new(rings[-1])


def gear_outline(teeth, root, tip):
    pitch = math.tau / teeth
    out = []
    for k in range(teeth):
        for f, r in ((0.0, root), (0.18, tip), (0.42, tip), (0.6, root)):
            a = (k + f) * pitch
            out.append((math.cos(a) * r, math.sin(a) * r))
    return out


def circle(radius, n):
    return [
        (math.cos(i * math.tau / n) * radius, math.sin(i * math.tau / n) * radius)
        for i in range(n)
    ]


def build_shape(bm, shape, lod, whole):
    """Adds one sub-shape to `bm` in its own frame. `whole` is the size of the piece."""
    kind = shape["type"]
    if kind == "box":
        box(bm, shape["size"])
    elif kind == "rounded_box":
        rounded_box(bm, shape["size"], shape["radius"], lod, whole)
    elif kind == "cylinder":
        r, h = shape["radius"], shape["height"] / 2
        n = segments(r, lod, shape.get("segments"))
        lathe(bm, [[0, -h], [r, -h], [r, h], [0, h]], n, lod, max(r, h))
    elif kind == "sphere":
        r = shape["radius"]
        n = segments(r, lod)
        rings = max(3, n // 2 + (1 if lod == 0 else 0))
        profile = [
            [r * math.sin(i * math.pi / rings), -r * math.cos(i * math.pi / rings)]
            for i in range(rings + 1)
        ]
        lathe(bm, profile, n, 0, r)
    elif kind == "lathe":
        profile = shape["profile"]
        widest = max(p[0] for p in profile)
        tall = max(p[1] for p in profile) - min(p[1] for p in profile)
        n = segments(widest, lod, shape.get("segments"))
        lathe(bm, profile, n, lod, max(widest, tall))
    elif kind == "extrude":
        outline = shape["outline"]
        size = max(max(abs(c) for c in p) for p in outline) * 2
        extrude(bm, outline, shape.get("holes", []), shape["height"], lod, size)
    elif kind == "tube":
        path = shape["path"]
        lo = [min(p[i] for p in path) for i in range(3)]
        hi = [max(p[i] for p in path) for i in range(3)]
        size = max(max(h - l for h, l in zip(hi, lo)), shape["radius"] * 2)
        tube(bm, path, shape["radius"], shape.get("sides", 12), shape.get("closed", False),
             lod, size)
    elif kind == "torus":
        major, minor = shape["major_radius"], shape["minor_radius"]
        n = max(segments(major, lod) + (8, 2, 0)[lod], 6)
        path = [(c[0], 0.0, c[1]) for c in circle(major, n)]
        tube(bm, path, minor, 20, True, lod, major, keep=True)
    elif kind == "gear":
        teeth = shape["teeth"]
        outline = gear_outline(teeth, shape["root_radius"], shape["tip_radius"])
        bore = shape.get("bore_radius", 0.0)
        holes = [circle(bore, segments(bore, lod))] if bore > 0 else []
        # Teeth are the gear: they are never simplified away.
        extrude(bm, outline, holes, shape["thickness"], 0, shape["tip_radius"] * 2)
    else:
        raise ValueError(f"unknown shape {kind}")


def placement(sub):
    """The sub-shape's rotation (degrees about X, then Y, then Z axes of its parent, as the
    app's `mesh::transform`) and position."""
    rx, ry, rz = (math.radians(a) for a in sub.get("rotation_deg", (0, 0, 0)))
    turn = (
        Matrix.Rotation(rx, 4, "X") @ Matrix.Rotation(ry, 4, "Y") @ Matrix.Rotation(rz, 4, "Z")
    )
    return Matrix.Translation(sub.get("position", (0, 0, 0))) @ turn


# The app's frame (Y up, front +Z) to Blender's (Z up, front -Y).
TO_BLENDER = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))

MATERIALS = {}


def linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def material(colour):
    """One material per colour, shared by every piece. `None` takes the part's own colour."""
    key = tuple(round(c, 4) for c in colour) if colour else None
    if key not in MATERIALS:
        name = "part" if key is None else "paint_%02x%02x%02x" % tuple(
            int(round(max(0.0, min(1.0, c)) * 255)) for c in key
        )
        mat = bpy.data.materials.new(name)
        mat.use_nodes = True
        shader = mat.node_tree.nodes.get("Principled BSDF")
        # The sheet's colours are sRGB, as the app writes them; Blender's are linear.
        rgba = (*(linear(c) for c in (key or (0.7, 0.7, 0.75))), 1.0)
        shader.inputs["Base Color"].default_value = rgba
        shader.inputs["Roughness"].default_value = 0.6
        mat.diffuse_color = rgba
        MATERIALS[key] = mat
    return MATERIALS[key]


def sub_mesh(sub, lod, whole):
    bm = bmesh.new()
    build_shape(bm, sub["shape"], lod, whole)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.transform(placement(sub))
    return bm


def extent(bm):
    lo = Vector((min(v.co[i] for v in bm.verts) for i in range(3)))
    hi = Vector((max(v.co[i] for v in bm.verts) for i in range(3)))
    return lo, hi


def build_piece(item, lod, collection, name):
    """One level of detail of a piece as a single object with a material per colour."""
    # The piece's size, from its first level.
    boxes = []
    for sub in item["shapes"]:
        bm = sub_mesh(sub, 0, 1e9)
        boxes.append(extent(bm))
        bm.free()
    lo = Vector((min(b[0][i] for b in boxes) for i in range(3)))
    hi = Vector((max(b[1][i] for b in boxes) for i in range(3)))
    whole = (hi - lo).length

    mesh = bpy.data.meshes.new(name)
    joined = bmesh.new()
    slots = []
    for sub, (a, b) in zip(item["shapes"], boxes):
        if (b - a).length < LEAVE_OUT[lod] * whole:
            continue
        mat = material(sub.get("color"))
        if mat not in slots:
            slots.append(mat)
            mesh.materials.append(mat)
        bm = sub_mesh(sub, lod, whole)
        for f in bm.faces:
            f.material_index = slots.index(mat)
            f.smooth = True
        temp = bpy.data.meshes.new("temp")
        bm.to_mesh(temp)
        bm.free()
        joined.from_mesh(temp)
        bpy.data.meshes.remove(temp)
    joined.transform(TO_BLENDER)
    bmesh.ops.triangulate(joined, faces=joined.faces)
    joined.to_mesh(mesh)
    joined.free()
    mesh.set_sharp_from_angle(angle=math.radians(SMOOTH_DEG[lod]))
    obj = bpy.data.objects.new(name, mesh)
    collection.objects.link(obj)
    return obj, len(mesh.polygons)


def file_name(item):
    return f"{item['kind']}_{item['name'].replace(' ', '_')}"


def export(objects, path):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objects:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=True,
        export_apply=True,
        export_yup=True,
        export_normals=True,
        export_texcoords=False,
        export_materials="EXPORT",
        export_animations=False,
        export_cameras=False,
        export_lights=False,
    )


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else sys.argv[1:]
    only = args[args.index("--only") + 1] if "--only" in args else None
    keep_blend = "--blend" in args
    bpy.ops.wm.read_factory_settings(use_empty=True)
    os.makedirs(OUT, exist_ok=True)
    with open(SHEET) as f:
        sheet = json.load(f)
    manifest = []
    for index, item in enumerate(sheet):
        stem = file_name(item)
        entry = {k: v for k, v in item.items() if k != "shapes"}
        entry["file"] = stem + ".glb"
        if only and only not in (item["name"], stem):
            continue
        piece = bpy.data.collections.new(stem)
        bpy.context.scene.collection.children.link(piece)
        objects, counts = [], []
        for lod in range(LODS):
            obj, triangles = build_piece(item, lod, piece, f"lod{lod}")
            objects.append(obj)
            counts.append(triangles)
        export(objects, os.path.join(OUT, stem + ".glb"))
        entry["triangles"] = counts
        manifest.append(entry)
        print(f"{stem}: {counts}")
        # In the .blend: pieces on a grid, the simpler levels behind the full one.
        for lod, obj in enumerate(objects):
            obj.name = f"{stem}.lod{lod}"
            obj.data.name = obj.name
            obj.location = ((index % 7) * 24.0, -(index // 7) * 30.0 - lod * 0.0, 0.0)
            obj.hide_set(lod > 0)
            obj.hide_render = lod > 0
    if not only:
        with open(os.path.join(OUT, "manifest.json"), "w") as f:
            json.dump(manifest, f, indent=1)
            f.write("\n")
        total = [sum(m["triangles"][i] for m in manifest) for i in range(LODS)]
        print("all pieces:", total)
    if keep_blend:
        bpy.ops.wm.save_as_mainfile(
            filepath=os.path.join(HERE, "palace_items.blend"), compress=True
        )


if __name__ == "__main__":
    main()
