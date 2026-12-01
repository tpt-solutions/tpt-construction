// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bounding-volume hierarchy over axis-aligned boxes.
//!
//! [`Bvh::build`] sorts the items into a tree by recursive median splits on the
//! longest axis of the centroid spread. Building costs O(n log n). A query visits
//! only the nodes whose boxes overlap the query, so each query costs roughly
//! O(log n + k) for k hits, and it needs no per-query scan.
//!
//! The tree is immutable once built. Rebuild it when the items change.

use crate::{BoundingBox, Clash, Point3};

/// Leaves hold at most this many items.
const LEAF_SIZE: usize = 8;

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: BoundingBox,
    /// For a leaf, the first item index. For an inner node, the left child index.
    first: u32,
    /// For a leaf, the item count (non-zero). For an inner node, zero.
    count: u32,
    /// For an inner node, the right child index.
    right: u32,
}

/// A bounding-volume hierarchy holding items of type `T`, each with a box.
#[derive(Clone, Debug)]
pub struct Bvh<T> {
    nodes: Vec<Node>,
    items: Vec<(BoundingBox, T)>,
}

fn union(a: &BoundingBox, b: &BoundingBox) -> BoundingBox {
    BoundingBox::from_corners(
        Point3::new(
            a.min.x.min(b.min.x),
            a.min.y.min(b.min.y),
            a.min.z.min(b.min.z),
        ),
        Point3::new(
            a.max.x.max(b.max.x),
            a.max.y.max(b.max.y),
            a.max.z.max(b.max.z),
        ),
    )
}

fn centre(b: &BoundingBox) -> [f64; 3] {
    [
        0.5 * (b.min.x + b.max.x),
        0.5 * (b.min.y + b.max.y),
        0.5 * (b.min.z + b.max.z),
    ]
}

impl<T> Bvh<T> {
    /// Build a hierarchy over `items`. Boxes with non-finite corners are kept but
    /// never returned by a query, because they cannot be compared.
    pub fn build(items: Vec<(BoundingBox, T)>) -> Self {
        let mut bvh = Bvh {
            nodes: Vec::new(),
            items: Vec::with_capacity(items.len()),
        };
        if items.is_empty() {
            return bvh;
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        let centres: Vec<[f64; 3]> = items.iter().map(|(b, _)| centre(b)).collect();
        bvh.build_node(&items, &centres, &mut order, 0);
        // Reorder items to match the leaf order, so leaves are contiguous.
        let mut slots: Vec<Option<(BoundingBox, T)>> = items.into_iter().map(Some).collect();
        // Every index appears once in `order`, so every slot is taken exactly once.
        bvh.items = order.iter().filter_map(|&i| slots[i].take()).collect();
        bvh
    }

    /// Number of items in the hierarchy.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the hierarchy holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Recursively build the node for `order[..]` and return its index. The caller's
    /// `order` is partitioned in place, so each leaf names a contiguous run of it.
    fn build_node(
        &mut self,
        items: &[(BoundingBox, T)],
        centres: &[[f64; 3]],
        order: &mut [usize],
        base: usize,
    ) -> u32 {
        let bounds = order
            .iter()
            .map(|&i| items[i].0)
            .reduce(|a, b| union(&a, &b))
            .unwrap_or_else(BoundingBox::empty);
        let index = self.nodes.len() as u32;
        if order.len() <= LEAF_SIZE {
            self.nodes.push(Node {
                bounds,
                first: base as u32,
                count: order.len() as u32,
                right: 0,
            });
            return index;
        }
        // Split on the axis where the centroids spread most.
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &i in order.iter() {
            for k in 0..3 {
                lo[k] = lo[k].min(centres[i][k]);
                hi[k] = hi[k].max(centres[i][k]);
            }
        }
        let axis = (0..3)
            .max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b])))
            .unwrap_or(0);
        let mid = order.len() / 2;
        order.select_nth_unstable_by(mid, |&a, &b| centres[a][axis].total_cmp(&centres[b][axis]));
        // Placeholder for this node; children are pushed after it.
        self.nodes.push(Node {
            bounds,
            first: 0,
            count: 0,
            right: 0,
        });
        let (left_slice, right_slice) = order.split_at_mut(mid);
        let left = self.build_node(items, centres, left_slice, base);
        let right = self.build_node(items, centres, right_slice, base + mid);
        let node = &mut self.nodes[index as usize];
        node.first = left;
        node.right = right;
        index
    }

    /// Items whose boxes overlap `query`, in no particular order.
    pub fn query(&self, query: &BoundingBox) -> Vec<&T> {
        let mut out = Vec::new();
        if self.nodes.is_empty() {
            return out;
        }
        let mut stack = vec![0u32];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if !node.bounds.intersects(query) {
                continue;
            }
            if node.count > 0 {
                let start = node.first as usize;
                for (b, t) in &self.items[start..start + node.count as usize] {
                    if b.intersects(query) {
                        out.push(t);
                    }
                }
            } else {
                stack.push(node.first);
                stack.push(node.right);
            }
        }
        out
    }

    /// Visit every pair of items whose boxes overlap, once each, as indices into the
    /// hierarchy's item order (`i < j`). The callback sees `(i, j)`.
    pub fn for_each_overlapping_pair(&self, mut f: impl FnMut(usize, usize)) {
        for i in 0..self.items.len() {
            let b = self.items[i].0;
            let mut stack = vec![0u32];
            while let Some(n) = stack.pop() {
                let node = &self.nodes[n as usize];
                if !node.bounds.intersects(&b) {
                    continue;
                }
                if node.count > 0 {
                    let start = node.first as usize;
                    let leaf = &self.items[start..start + node.count as usize];
                    for (offset, (other, _)) in leaf.iter().enumerate() {
                        let j = start + offset;
                        if j > i && other.intersects(&b) {
                            f(i, j);
                        }
                    }
                } else {
                    stack.push(node.first);
                    stack.push(node.right);
                }
            }
        }
    }

    /// The item at `index` in the hierarchy's order.
    pub fn item(&self, index: usize) -> Option<&(BoundingBox, T)> {
        self.items.get(index)
    }
}

/// Clashes between boxes found with a [`Bvh`], in the same form as
/// [`detect_clashes`](crate::detect_clashes). Overlap volume is the intersection of the
/// two boxes. Pairs are reported once each, with the item that came first in `items`
/// as `a`.
pub fn detect_clashes_bvh<I: Clone + Eq>(items: &[(I, BoundingBox)]) -> Vec<Clash<I>> {
    let tagged: Vec<(BoundingBox, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, (_, b))| (*b, i))
        .collect();
    let bvh = Bvh::build(tagged);
    let mut clashes = Vec::new();
    bvh.for_each_overlapping_pair(|i, j| {
        let (Some(&(bi, ii)), Some(&(bj, jj))) = (bvh.item(i), bvh.item(j)) else {
            return;
        };
        let (a, b, box_a, box_b) = if ii < jj {
            (ii, jj, bi, bj)
        } else {
            (jj, ii, bj, bi)
        };
        clashes.push(Clash {
            a: items[a].0.clone(),
            b: items[b].0.clone(),
            overlap_volume: overlap(box_a, box_b),
        });
    });
    clashes
}

fn overlap(a: BoundingBox, b: BoundingBox) -> f64 {
    let ox = (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0);
    let oy = (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0);
    let oz = (a.max.z.min(b.max.z) - a.min.z.max(b.min.z)).max(0.0);
    ox * oy * oz
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(x: f64, y: f64, z: f64, s: f64) -> BoundingBox {
        BoundingBox::from_corners(Point3::new(x, y, z), Point3::new(x + s, y + s, z + s))
    }

    /// Deterministic pseudo-random boxes in a `span` × `span` × `span/10` domain.
    fn boxes(n: usize, span: f64, seed: u64) -> Vec<BoundingBox> {
        let mut s = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let mut next = move || {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..n)
            .map(|_| {
                let x = next() * span;
                let y = next() * span;
                let z = next() * span / 10.0;
                bx(x, y, z, 0.5 + next() * 2.0)
            })
            .collect()
    }

    #[test]
    fn query_matches_a_linear_scan() {
        let items: Vec<(BoundingBox, usize)> = boxes(500, 100.0, 7)
            .into_iter()
            .enumerate()
            .map(|(i, b)| (b, i))
            .collect();
        let bvh = Bvh::build(items.clone());
        for q in boxes(40, 100.0, 99) {
            let mut got: Vec<usize> = bvh.query(&q).into_iter().copied().collect();
            let mut want: Vec<usize> = items
                .iter()
                .filter(|(b, _)| b.intersects(&q))
                .map(|(_, i)| *i)
                .collect();
            got.sort_unstable();
            want.sort_unstable();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn bvh_clashes_match_brute_force() {
        let items: Vec<(usize, BoundingBox)> =
            boxes(400, 60.0, 3).into_iter().enumerate().collect();
        let mut fast = detect_clashes_bvh(&items);
        let mut slow = crate::detect_clashes(&items);
        let key = |c: &Clash<usize>| (c.a.min(c.b), c.a.max(c.b));
        fast.sort_by_key(key);
        slow.sort_by_key(key);
        assert_eq!(fast.len(), slow.len());
        for (f, s) in fast.iter().zip(&slow) {
            assert_eq!(key(f), key(s));
            assert!((f.overlap_volume - s.overlap_volume).abs() < 1e-9);
        }
    }

    #[test]
    fn empty_and_single_item_hierarchies_are_fine() {
        let empty: Bvh<usize> = Bvh::build(Vec::new());
        assert!(empty.is_empty());
        assert!(empty.query(&bx(0.0, 0.0, 0.0, 1.0)).is_empty());
        let one = Bvh::build(vec![(bx(0.0, 0.0, 0.0, 1.0), 5usize)]);
        assert_eq!(one.len(), 1);
        assert_eq!(one.query(&bx(0.5, 0.5, 0.5, 1.0)), vec![&5usize]);
    }

    /// Milestone: clash detection on 100,000 elements in under 5 seconds. Run in
    /// release mode: `cargo test -p tpt-c-geometry --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "benchmark: run in release mode"]
    fn benchmark_100k_element_clash_detection() {
        let items: Vec<(usize, BoundingBox)> =
            boxes(100_000, 1000.0, 42).into_iter().enumerate().collect();
        let start = std::time::Instant::now();
        let clashes = detect_clashes_bvh(&items);
        let elapsed = start.elapsed();
        println!("100k elements: {} clashes in {elapsed:?}", clashes.len());
        assert!(elapsed.as_secs_f64() < 5.0, "took {elapsed:?}");
    }
}
