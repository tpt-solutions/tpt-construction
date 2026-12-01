# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `graph::ModelGraph`: an adjacency graph over a `Project` with containment,
  material (`RelatesTo`) and definition (`DefinesBy`) edges, string interning
  (`graph::Interner`), and queries for an element's containers and for
  elements by material or by property or quantity set name. Element listed
  under both a site and a storey keeps both chains.
- `mock::mock_project(elements, storeys)`: a deterministic mock project for
  scale tests and benchmarks, plus an ignored release benchmark (100,000
  elements build in about 135 ms in release on the development machine).
- `Element::validate` and `Project::try_add_element`, which refuse duplicate ids
  and non-finite or negative quantities (`ModelError`). `add_element` is unchanged.
- Unit tests for element lookup and filtering, builder coverage, base-unit
  quantity conversion, serde round-trips of projects and elements, and
  rejected unknown tags (16 tests).
- Optional `schema` feature (`schemars`): `Project` and its element types implement `JsonSchema`. `tpt schema model` prints the schema.

## [0.1.0] - 2026-09-17

### Added

- `PropertyValue` (`Text`, `Number`, `Boolean`), `Property`, and
  `PropertySet` with `new` and `with`
- `Quantity` enum (`Length`, `Area`, `Volume`, `Count`, `Mass`, `Duration`)
  with `base_value`, plus `NamedQuantity` and `QuantitySet` with `new`
  and `with`
- `MaterialLayer` for layered element build-ups
- `Element` with builder methods `in_storey`, `classified`,
  `with_external_id`, `with_layer`, `with_property_set`,
  `with_quantity_set`; implements `Identified`
- Spatial and grouping containers: `Assembly`, `Zone`, `System`, `Storey`,
  `Building`, `Site`
- `Project` aggregate with `new`, `with_default_system`, `add_element`,
  `element`, `elements_of_category`, and `element_count`
