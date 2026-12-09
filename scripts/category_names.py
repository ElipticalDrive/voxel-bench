#!/usr/bin/env python3
"""Rewrites graph text from the old spelling of input types (Rust type names, `input world :
Arc<Vec<Change>>`) to their category names (`input world : world`), in place. An input of
what is now a part of the world (its changes, materials, pictures, lights, sunlight) becomes an
input of the world.

    scripts/category_names.py FILE...     (graph files, or any file holding graph text)

Only an input line's type is rewritten (`input NAME : TYPE`, also inside a string of a Rust
file); a file left unchanged is not written. Prints each file it changed.
"""
import re
import sys

# The old name of each type the library carried when the names changed (module paths joined by
# `.` here, by `::` in graph text), and its category.
OLD = {
    'Arc<Field<Hit>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Not<Mark,Not<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Has<Mark,Not<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Has<Mark,Not<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Not<Mark,Has<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Not<Mark,Has<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Has<Mark,Has<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Has<Mark,Has<Direction,Not<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Not<Mark,Not<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Not<Mark,Not<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Has<Mark,Not<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Has<Mark,Not<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Not<Mark,Has<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Not<Mark,Has<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Not<Orientation,Has<Mark,Has<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'Arc<Field<Hit<Has<Orientation,Has<Mark,Has<Direction,Has<Place,Nil>>>>>>>': 'field of hits',
    'View': 'camera data',
    'Arc<Vec<Material>>': 'world',
    'Lights': 'world',
    'Arc<Pictures>': 'world',
    'Arc<Field<[f32;3]>>': 'field of vectors',
    'Arc<Vec<Light>>': 'world',
    'Arc<dyn Camera>': 'cameras',
    'Arc<dyn RayQuery>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Not<Mark,Not<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Has<Mark,Not<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Has<Mark,Not<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Not<Mark,Has<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Not<Mark,Has<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Has<Mark,Has<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Has<Mark,Has<Direction,Not<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Not<Mark,Not<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Not<Mark,Not<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Has<Mark,Not<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Has<Mark,Not<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Not<Mark,Has<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Not<Mark,Has<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Not<Orientation,Has<Mark,Has<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<dyn RayQuery<Has<Orientation,Has<Mark,Has<Direction,Has<Place,Nil>>>>>>': 'ray queries',
    'Arc<Vec<Change>>': 'world',
    'Arc<Vec<Quad>>': 'quads',
    'Arc<dyn VoxelVolume>': 'voxel volumes',
    'Arc<Vec<Face>>': 'faces',
    'Arc<Vec<Block>>': 'blocks',
    'sync.Arc<field.Field<faces.Sample>>': 'field of face samples',
    'Arc<Field<Rgb8>>': 'field of colours of 8 bits',
    'Arc<Vec<Breach>>': 'contract breaches',
    'Arc<dyn Heightfield>': 'heightfields',
    'Arc<Vec<Tile>>': 'tiles',
    'Arc<Vec<Triangle>>': 'triangles',
    'sync.Arc<field.Field<heightfield.Sample>>': 'field of column samples',
    'Arc<Vec<Point>>': 'points',
    'sync.Arc<field.Field<camera.Sample>>': 'field of camera rays',
    'sync.Arc<field.Field<voxel_volume.Sample>>': 'field of volume samples',
    'Arc<Field<BoxSample>>': 'field of volume box samples',
    'Arc<Field<WalkSample>>': 'field of volume walk samples',
}

OLD = {old.replace(".", "::"): new for old, new in OLD.items()}
NAMES = sorted(OLD, key=len, reverse=True)
LINE = re.compile(r"(input\s+[A-Za-z_][A-Za-z0-9_]*\s*:\s*)(" + "|".join(map(re.escape, NAMES)) + r")(?=\s|$|\\n|\"|#)", re.M)


def main(files):
    for f in files:
        text = open(f).read()
        new = LINE.sub(lambda m: m.group(1) + OLD[m.group(2)], text)
        if new != text:
            open(f, "w").write(new)
            print(f)


if __name__ == "__main__":
    main(sys.argv[1:])
