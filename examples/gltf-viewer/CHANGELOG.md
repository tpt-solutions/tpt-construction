# Changelog

All notable changes to this example are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Example that cuts openings out of an IFC file's elements (`subtract_openings`) and
  writes the geometry as glTF (`export_meshes`) for a static three.js viewer in
  `web/index.html`. The viewer was not opened in a browser during development.
- `test-data/ifc/extruded-walls-openings.ifc`: an IFC4 fixture with a rectangular
  window and a round hole, used by this example and its test.
