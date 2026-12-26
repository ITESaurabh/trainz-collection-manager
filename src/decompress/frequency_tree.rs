//! An adaptive Huffman tree: values that occur often get short codes.
//!
//! The tree is not stored in the file. The game started with the same tree and
//! changed it after every value, so we have to make exactly the same changes in
//! the same order. One difference, even in how a tie is decided, and everything
//! after it comes out wrong. Test any change here against real addons.

use super::bits::BitReader;
use crate::error::Result;

/// When this many values have been counted, all counts are halved.
const REBUILD_AT: u32 = 0x8000;

const NO_PARENT: usize = usize::MAX;

#[derive(Clone, Copy)]
enum Node {
    /// The end of a code, with the value it stands for.
    Leaf(usize),
    /// Position of the first child. The second child comes right after it.
    Branch(usize),
}

/// The nodes stay sorted by count, with the root last.
pub struct FrequencyTree {
    nodes: Vec<Node>,
    counts: Vec<u32>,
    parents: Vec<usize>,
    leaf_positions: Vec<usize>,
    root: usize,
}

impl FrequencyTree {
    pub fn new(value_count: usize) -> FrequencyTree {
        let leaf_count = value_count.next_multiple_of(2);
        let node_count = 2 * leaf_count - 1;
        let mut tree = FrequencyTree {
            nodes: (0..leaf_count).map(Node::Leaf).collect(),
            counts: vec![1; leaf_count],
            parents: vec![NO_PARENT; node_count],
            leaf_positions: (0..leaf_count).collect(),
            root: node_count - 1,
        };
        for position in leaf_count..node_count {
            let child = (position - leaf_count) * 2;
            tree.nodes.push(Node::Branch(child));
            tree.counts
                .push(tree.counts[child] + tree.counts[child + 1]);
            tree.point_children_to(position);
        }
        // Higher than any real count, so that searches stop here.
        tree.counts.push(u32::MAX);
        tree
    }

    /// Follows the bits from the root down to a value.
    pub fn read(&mut self, bits: &mut BitReader) -> Result<usize> {
        let mut position = self.root;
        loop {
            match self.nodes[position] {
                Node::Branch(child) => position = child + bits.bit()?,
                Node::Leaf(value) => {
                    self.count(value);
                    return Ok(value);
                }
            }
        }
    }

    /// Adds one to a value and to every branch above it, and moves the nodes
    /// that now have a higher count than their neighbours.
    fn count(&mut self, value: usize) {
        if self.counts[self.root] >= REBUILD_AT {
            self.rebuild();
        }
        let mut position = self.leaf_positions[value];
        while position != self.root {
            self.counts[position] += 1;
            let count = self.counts[position];
            if self.counts[position + 1] < count {
                let mut last_lower = position + 1;
                while self.counts[last_lower + 1] < count {
                    last_lower += 1;
                }
                self.counts.swap(position, last_lower);
                self.nodes.swap(position, last_lower);
                self.point_children_to(position);
                self.point_children_to(last_lower);
                position = last_lower;
            }
            position = self.parents[position];
        }
        self.counts[self.root] += 1;
    }

    /// Halves the counts of all values and builds the branches again.
    ///
    /// This happens in place: the old branches are free slots, and `next` is
    /// the first of them that has not been filled yet.
    fn rebuild(&mut self) {
        for position in 0..self.root {
            if let Node::Leaf(_) = self.nodes[position] {
                self.counts[position] = self.counts[position].div_ceil(2);
            }
        }
        self.parents.fill(NO_PARENT);

        let mut leaves_after_next = self.leaf_positions.len();
        let mut next = 0;
        for child in (0..self.root).step_by(2) {
            while let Node::Leaf(_) = self.nodes[next] {
                leaves_after_next -= 1;
                next += 1;
            }
            let mut slot = next;
            next += 1;
            let count = self.counts[child] + self.counts[child + 1];

            if slot > 0 && self.counts[slot - 1] > count {
                // Move the nodes with a higher count up to make room.
                while slot > 0 && self.counts[slot - 1] > count {
                    self.move_node(slot - 1, slot);
                    slot -= 1;
                }
            } else {
                // Move the leaves with a lower count down into the free slot.
                while leaves_after_next > 0 {
                    let Some(leaf) = self.next_leaf(next) else {
                        break;
                    };
                    if self.counts[leaf] >= count {
                        break;
                    }
                    self.move_node(leaf, slot);
                    self.nodes[leaf] = Node::Branch(0);
                    leaves_after_next -= 1;
                    slot = next;
                    next += 1;
                }
            }
            self.counts[slot] = count;
            self.nodes[slot] = Node::Branch(child);
            self.point_children_to(slot);
        }
    }

    fn next_leaf(&self, start: usize) -> Option<usize> {
        (start..self.root).find(|&position| matches!(self.nodes[position], Node::Leaf(_)))
    }

    fn move_node(&mut self, from: usize, to: usize) {
        self.counts[to] = self.counts[from];
        self.nodes[to] = self.nodes[from];
        self.point_children_to(to);
    }

    /// Tells the children of the node at `position`, or the value if it is a
    /// leaf, where that node is now.
    fn point_children_to(&mut self, position: usize) {
        match self.nodes[position] {
            Node::Leaf(value) => self.leaf_positions[value] = position,
            Node::Branch(child) => {
                self.parents[child] = position;
                self.parents[child + 1] = position;
            }
        }
    }
}
