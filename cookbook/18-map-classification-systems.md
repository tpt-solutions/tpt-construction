# 18. Map classification systems

> **Crates used:** `tpt-c-classification`

Estimates, specifications and asset registers use standard codes such as
MasterFormat or UniFormat, but project teams name things in their own words.
`tpt-c-classification` holds the code types, the built-in division titles for
MasterFormat and UniFormat, and a two-way map from a project's category
names to standard codes.

The crate has no OmniClass or Uniclass title tables. It can name those
systems in a code, but it cannot look up their titles.

## Cargo.toml

```toml
[dependencies]
tpt-c-classification = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_classification::{
    masterformat, uniformat, Classification, ClassificationSystem, ProjectClassificationMap,
};

fn main() {
    // Project-specific category names on the left, standard codes on the
    // right. Each category is mapped once to one classification.
    let mut map = ProjectClassificationMap::new();
    map.insert(
        "foundation-slab",
        Classification::new(ClassificationSystem::MasterFormat, "03 30 00")
            .with_title("Cast-in-Place Concrete"),
    );
    map.insert(
        "external-wall",
        Classification::new(ClassificationSystem::UniFormat, "B2010")
            .with_title("Exterior Walls"),
    );
    map.insert(
        "site-drainage",
        Classification::new(ClassificationSystem::MasterFormat, "33 40 00")
            .with_title("Storm Utility Drainage"),
    );

    // Forward lookup: from the project's own category to its standard code.
    for category in ["foundation-slab", "external-wall", "roof-finish"] {
        match map.classify(category) {
            Some(c) => println!(
                "{category:<16} -> {:?} {} ({})",
                c.system,
                c.code,
                c.title.as_deref().unwrap_or("untitled")
            ),
            None => println!("{category:<16} -> unmapped, needs review"),
        }
    }

    // Reverse lookup: from a standard code back to the project category, for
    // example when importing an estimate that uses MasterFormat codes.
    let back = map.category_for(ClassificationSystem::MasterFormat, "33 40 00");
    println!("MasterFormat 33 40 00 is used for {:?}", back);

    // Division titles come from the built-in tables. They are keyed by the
    // division (two digits) or the UniFormat group letter, not by a full code.
    println!(
        "MasterFormat 03 -> {}",
        masterformat::title_for("03").unwrap_or("unknown")
    );
    println!(
        "UniFormat B -> {}",
        uniformat::title_for("B").unwrap_or("unknown")
    );
    println!(
        "MasterFormat 03 30 00 title from the table: {:?}",
        masterformat::title_for("03 30 00")
    );
}
```

## Run it

```bash
cargo run
```

Output:

```text
foundation-slab  -> MasterFormat 03 30 00 (Cast-in-Place Concrete)
external-wall    -> UniFormat B2010 (Exterior Walls)
roof-finish      -> unmapped, needs review
MasterFormat 33 40 00 is used for Some("site-drainage")
MasterFormat 03 -> Concrete
UniFormat B -> Shell
MasterFormat 03 30 00 title from the table: None
```

## How it works

1. `Classification::new` takes a system and a code. `with_title` adds a
   human-readable name, which is optional.
2. `ProjectClassificationMap::insert` registers a category. It stores the
   mapping in both directions, so one call gives you `classify` (category to
   code) and `category_for` (code back to category).
3. `masterformat::title_for` and `uniformat::title_for` return titles from
   the built-in tables. MasterFormat is keyed by the two-digit division
   (`"03"`), and UniFormat by the group letter (`"B"`). A full code such as
   `"03 30 00"` is not in the table, so use the code's division for the title.
4. A category that has no mapping returns `None`. Treat that as "needs
   review", not as an error to hide.

Caveat: `insert` does not remove the old reverse entry when a category is
re-mapped. After `insert("foundation-slab", "03 30 00")` followed by
`insert("foundation-slab", "03 31 00")`, `classify` returns `03 31 00`, but
`category_for(MasterFormat, "03 30 00")` still returns `foundation-slab`
(`crates/tpt-c-classification/src/lib.rs:147-153`). Check for stale mappings
before you rely on the reverse direction.
