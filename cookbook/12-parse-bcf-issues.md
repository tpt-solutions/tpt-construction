# 12. Parse BCF issues

> **Crates used:** `tpt-c-bcf`

BCF (BIM Collaboration Format) is the XML-in-a-zip format coordination
tools use to exchange issues ("topics") with their comments and viewpoints.
`tpt-c-bcf` parses a `markup.bcf` document into typed Rust values and writes
them back out, using a small dependency-free XML reader.

## Cargo.toml

```toml
[dependencies]
tpt-c-bcf = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_bcf::{BcfMarkup, TopicStatus};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A BCF markup file as exported by a coordination tool. In a real project
    // you would read it from the .bcfzip archive's topic folder instead.
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Markup>
  <Topic Guid="topic-1" TopicType="Clash" TopicStatus="in_progress">
    <Title>Wall clashes with beam</Title>
    <Priority>high</Priority>
    <CreatedBy>alice</CreatedBy>
    <CreationDate>2026-01-01T00:00:00Z</CreationDate>
    <AssignedTo>bob</AssignedTo>
    <Description>Two elements overlap.</Description>
  </Topic>
  <Comment Guid="c1" Author="bob" Date="2026-01-02T00:00:00Z">
    <Comment>Confirmed clash.</Comment>
  </Comment>
  <Viewpoints>
    <Viewpoint Guid="vp1">
      <Description>Clash zoomed view</Description>
    </Viewpoint>
  </Viewpoints>
</Markup>"#;

    // Parse the markup. Missing required elements come back as BcfError,
    // never as a panic.
    let markup = BcfMarkup::from_xml(xml)?;

    let topic = &markup.topic;
    println!("Topic {}: {}", topic.guid, topic.title);
    println!(
        "  type={} status={:?} priority={:?}",
        topic.topic_type.as_deref().unwrap_or("-"),
        topic.status,
        topic.priority,
    );
    println!(
        "  created by {} on {}, assigned to {}",
        topic.created_by.as_deref().unwrap_or("?"),
        topic.creation_date.as_deref().unwrap_or("?"),
        topic.assigned_to.as_deref().unwrap_or("nobody"),
    );

    for comment in &markup.comments {
        println!("  comment {} by {}: {}", comment.guid, comment.author, comment.text);
    }
    for vp in &markup.viewpoints {
        println!(
            "  viewpoint {} ({})",
            vp.guid,
            vp.description.as_deref().unwrap_or("no description"),
        );
    }

    // Business rule: anything not yet closed goes on the coordination agenda.
    if topic.status != TopicStatus::Closed {
        println!("open on the agenda: {}", topic.title);
    }

    // Round trip: write it back out as BCF-style XML and read it again.
    let written = markup.to_xml();
    let reread = BcfMarkup::from_xml(&written)?;
    assert_eq!(markup, reread);
    println!("round trip ok ({} bytes of XML)", written.len());

    Ok(())
}
```

## Run it

```bash
cargo run
```

Output:

```text
Topic topic-1: Wall clashes with beam
  type=Clash status=InProgress priority=Some(High)
  created by alice on 2026-01-01T00:00:00Z, assigned to bob
  comment c1 by bob: Confirmed clash.
  viewpoint vp1 (Clash zoomed view)
open on the agenda: Wall clashes with beam
round trip ok (623 bytes of XML)
```

## How it works

1. `BcfMarkup::from_xml` parses one markup document. A missing `Topic`,
   `Title`, or comment `Guid` is a `BcfError::Missing`, and malformed XML is
   a `BcfError::Xml` with a byte offset, so bad files fail cleanly.
2. Status and priority are enums (`TopicStatus`, `TopicPriority`). Any other
   string is kept in the `Other` variant rather than rejected.
3. `to_xml` writes the markup back out. Parsing that output yields an equal
   `BcfMarkup`, which the recipe checks with `assert_eq!`.
4. A `.bcfzip` holds one folder per topic, each with its own `markup.bcf`.
   Unzip it (any zip reader works) and call `from_xml` on each file.
