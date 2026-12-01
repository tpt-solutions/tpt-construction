# tpt-c-qto-pack

Takeoff rule packs: installable, versioned, self-tested rule files that work like
plugins. Users install, update, pin and remove packs themselves. A pack is data, not
code, and the tool checks it before it is accepted, so packs do not need a maintainer
to review them.

Part of the [tpt-construction](../../README.md) workspace.

## Using packs

```sh
tpt pack install my-pack.json          # check, self-test, install
tpt pack update my-pack.json           # install a newer version; reports what it replaced
tpt pack list                          # installed packs, active version, pins
tpt pack pin acme/concrete 1.0.0       # keep using this version
tpt pack unpin acme/concrete           # back to the highest installed version
tpt pack remove acme/concrete --version 1.0.0
tpt pack check my-pack.json            # check and run samples without installing
tpt pack install https://example.org/acme-concrete.json --sha256 <HEX>   # from a URL

tpt qto model.json                                  # the bundled tpt/generic-takeoff
tpt qto model.json --pack acme/concrete             # an installed pack
tpt qto model.json --pack ./my-pack.json            # a pack file, without installing
```

URLs must be `https://`. The download uses the system `curl` with no shell, is capped at
5 MB, and follows only https redirects. Use `--sha256` with the hash the author publishes,
so a changed file is refused. Each installed version keeps an `origin.txt` beside it,
recording the URL or file, the fetch time, and the hash.

The store is a directory (`--packs-dir`, else `$TPT_PACKS_DIR`, else `~/.tpt/packs`).
Each version lives in its own folder, so an installed version cannot be silently
replaced:

```text
<store>/<namespace>/<name>/<version>/pack.json
<store>/<namespace>/<name>/pin          (optional)
```

Installing the same bytes again does nothing. Installing different bytes under an
existing version is refused, and the message says to bump the version. An update does
not override a pin, and the install message says which version stays active.

JSON output records the pack it came from:

```json
"pack": { "id": "tpt/generic-takeoff", "version": "1.1.0", "sha256": "…" }
```

## Writing a pack

A pack is one JSON file. The loader refuses unknown fields, so a misspelt key fails
instead of being ignored.

```json
{
  "format": "tpt-qto-pack",
  "format_version": 1,
  "id": "acme/concrete",
  "version": "1.0.0",
  "title": "Concrete by grade",
  "author": "Acme Estimating",
  "license": "MIT OR Apache-2.0",
  "jurisdiction": "none",
  "source": "Internal estimating convention. Not a national standard.",
  "min_opening_area_m2": 1.0,
  "rules": [
    {
      "id": "CO-03",
      "title": "Concrete volume by grade",
      "unit": "m3",
      "group_by": "grade",
      "terms": [
        {
          "select": { "material_contains": "concrete", "has_quantity": "GrossVolume" },
          "measure": { "kind": "sum", "quantity": "GrossVolume" }
        }
      ]
    }
  ],
  "samples": [
    {
      "name": "one slab",
      "model": { "id": "00000000-0000-0000-0000-000000000000", "name": "t", "default_system": "master_format", "elements": [] },
      "expect": []
    }
  ]
}
```

### Rules and terms

A rule adds up its **terms**, groups the total by `group_by`, and gives each group one
line. A rule with no matching elements gives no line.

- `group_by`: `all`, `category`, `storey`, or `grade` (from the material name, for
  example `C25`).
- Each term has a `select`, a `measure`, and an optional `factor` (default 1).

`select` filters elements. Every filter that is set must hold, and text comparisons
ignore case:

| Field | Meaning |
|---|---|
| `categories` | Category is one of these (empty means any) |
| `not_categories` | Category is not one of these |
| `category_prefix`, `not_category_prefix` | Category starts (or does not start) with this text |
| `material_contains` | First material layer's name contains this text |
| `has_quantity` | The element has this quantity |

`measure` says what each selected element contributes:

| `kind` | Value |
|---|---|
| `sum` | The named quantity |
| `net_volume` | The named area, less openings above `min_opening_area_m2` in that element, times its first material layer's thickness |
| `earthworks_cut`, `earthworks_fill` | Bank cut or fill between two elevation grids. Skipped when no grids are given |
| `count` | One per selected element (for `each` units) |
| `product` | The named `quantity` times the named `by` on the same element, for example `Length` times `Height`. An element missing either is skipped |

### Samples

Each sample is a small model with its expected lines. Samples run before a pack is
installed, and a pack whose sample fails is refused. Only the lines listed in `expect`
are checked. `tolerance` (default `1e-9`) is the allowed difference. Samples are how a
pack proves itself, so keep at least one.

### Source and honesty

`source` is printed on every line the pack produces. Write what the rules are based
on. If no standard is cited, say "convention" and do not claim compliance.

## Trust

Installing a pack changes the numbers `tpt qto` reports, so trust matters. What each
check gives you:

- `--sha256` proves the file is the one whose hash you were given. The hash must
  come from somewhere you trust, not from the same page as the file.
- `origin.txt` records where a version came from, so you can tell which source it
  was installed from.
- Samples prove the pack computes what its author said on the sample model. They do
  not prove the rules are right for your project.
- Packs are not signed, and that is deliberate. Anyone can publish a pack, and
  whoever installs it decides whom to trust. Install packs only from sources you
  trust, and use `--sha256` when the author publishes a hash.

## Safety

Packs contain no code. A pack can select elements and measure quantities, and that is
all. It cannot read files, call the network, or run scripts. A pack's id is checked
to be `namespace/name` with lowercase letters, digits and hyphens, so it cannot
escape the store directory.

## The bundled pack

`tpt/generic-takeoff` is bundled, installed on first use, and ships the ten NZ-style
takeoff conventions as data. Its output matches the built-in rules in
`tpt-c-qto-rules-nz` on the same model, which a test checks.

## JSON Schema

With the `schema` feature, `PackManifest` implements `JsonSchema`, and `tpt schema pack`
prints the schema for a pack file, so an editor can check a pack as it is written. The
schema describes the file format. The self-test samples are checked by `Pack::from_bytes`
when the pack loads, not by the schema.

## Limits

- Rule selection is deliberately simple: products are limited to two quantities on one element, and no
  references between rules. A pack that needs those is a candidate for a new `kind`.
- Packs are not signed. A hash identifies the exact file, but nothing proves who
  wrote it.
- URL installs need `curl` on the PATH. Packs are not signed; see "Trust" below.

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
