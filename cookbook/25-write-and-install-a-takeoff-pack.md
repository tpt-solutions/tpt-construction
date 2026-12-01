# 25. Write, check and install a takeoff pack

> **Crates used:** `tpt-c-qto-pack` (through the `tpt` command line)

A takeoff pack is one JSON file that describes quantity rules. You can write one, check
it, install it, update it and pin it, without anyone reviewing it. The tool runs the
pack's own samples before it accepts the pack, so a wrong pack is refused. This recipe
uses the `tpt` command line, so there is no Rust code to write.

## 1. Write the pack

Save this as `acme-concrete.json`. It cites no standard, so its `source` says so.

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

A sample with no elements proves little. Add a real small model with a known answer
before you rely on the pack.

## 2. Check it

```sh
tpt pack check acme-concrete.json
```

```text
ok: acme/concrete 1.0.0 — 1 rules, 1 samples passed
sha256 …
```

A misspelt key is refused and named. For example, `grup_by` fails with
`unknown field`.

## 3. Install, use, update, pin

```sh
tpt pack install acme-concrete.json
tpt qto model.json --pack acme/concrete

# A later version, from the same author:
tpt pack update acme-concrete-1.1.0.json      # reports 1.0.0 -> 1.1.0
tpt pack pin acme/concrete 1.0.0              # keep the old totals for a job in progress
tpt pack list
tpt pack unpin acme/concrete
```

Installing the same file twice changes nothing. Changing a file without bumping its
version is refused, so each version number always means one set of rules.

## Installing from a URL

```sh
tpt pack install https://example.org/acme-concrete-1.0.0.json --sha256 <HEX>
```

Use `--sha256` with the hash the author publishes. The download is refused if the file
does not match, and it is never written to the store. URLs must be `https://`.

## Notes

- The store is `~/.tpt/packs`, or `$TPT_PACKS_DIR`, or `--packs-dir`.
- The generic pack `tpt/generic-takeoff` is bundled and used by default.
- Every JSON output names the pack id, version and file hash that produced it.
- The format reference, with every `select` field and measure kind, is in
  [`crates/tpt-c-qto-pack/README.md`](../crates/tpt-c-qto-pack/README.md).
