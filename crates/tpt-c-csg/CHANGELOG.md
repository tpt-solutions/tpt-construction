# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `union`, `difference` and `intersection` on closed triangle meshes, by binary
  space partitioning. Tests cover overlapping, disjoint, touching, coplanar and
  containing cases, outward orientation, and volume identities on a 24-sided
  prism against a rotated box.
- Crate scaffold.
