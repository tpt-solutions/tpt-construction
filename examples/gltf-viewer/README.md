# gltf-viewer

An example that takes an IFC file, cuts its openings out of their hosts, writes the
result as glTF 2.0, and shows it in a static three.js page.

Part of the [tpt-construction](../../README.md) workspace.

## Run it

```bash
# 1. Write web/model.gltf from the bundled fixture (or pass INPUT.ifc OUTPUT.gltf).
cargo run -p gltf-viewer

# 2. Serve the web folder over HTTP. Browsers block file:// loads of model.gltf.
cd examples/gltf-viewer/web
python -m http.server 8000

# 3. Open http://localhost:8000 in a browser.
```

The fixture `test-data/ifc/extruded-walls-openings.ifc` has two walls. One has a
rectangular window cut by an exact box difference, which leaves 1.1 m³. The other has
a round hole cut by the polyhedral CSG difference (`tpt-c-csg`), which leaves about
1.1435 m³. The glTF positions and volumes were checked by decoding the embedded buffer
independently of the Rust code.

## What it shows, and what it does not

- Real triangle geometry from `tpt_c_gltf::export_meshes`, not placeholder cubes.
- Openings cut with `tpt_c_ifc::subtract_openings`. Anything it cannot cut is printed
  as `skipped:` and the host is shown uncut.
- The page loads three.js r160 from unpkg through an import map. It rotates the model
  from IFC's Z-up to the viewer's Y-up.

**Not verified in a browser.** The page was written without being opened in one,
because the build environment has no browser. Opening it and checking that the walls
render is the first thing to do.
