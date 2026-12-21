//! The graph of the documents and their links (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.9): checked at the
//! opening, once each source is open, by one walk in depth from the document opened,
//! `O(links)`. A composition that contains itself, directly or through a chain, is refused
//! with the chain; so is a nesting of instances deeper than `scene.composition.max_depth`.
//! The walk is iterative: no depth of the graph can overflow the stack of the thread.

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::compose::ComposeError;
use crate::compose::links::{LinkKind, each_link};
use crate::document::{Document, DocumentKey};
use crate::format::syntax::value::to_u32;

/// No index: the end of a list of edges, a node without deepest edge.
const NONE: u32 = u32::MAX;

/// Fixed (structure): the mark of a node the walk has not reached, the first of the three
/// marks of a walk in depth.
const UNSEEN: u8 = 0;

/// Fixed (structure): the mark of a node on the path of the walk: reached again, it closes a
/// cycle.
const OPEN: u8 = 1;

/// Fixed (structure): the mark of a node whose links are all walked, the third of the three
/// marks of a walk in depth.
const DONE: u8 = 2;

/// A link, from one node to another.
#[derive(Clone, Copy, Debug)]
struct Edge {
    to: u32,
    kind: LinkKind,
    next: u32,
}

/// What a check found.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct GraphReport {
    /// The documents reached from the one opened, itself included.
    pub documents: u32,
    /// The deepest nesting of instances under it.
    pub depth: u32,
}

/// The documents and their links. Its buffers keep their capacity from one check to the next.
#[derive(Default)]
pub struct CompositionGraph {
    keys: Vec<DocumentKey>,
    index: FastMap<StableId, u32>,
    /// The first and the last edge of each node: the edges keep the order they were added in.
    heads: Vec<(u32, u32)>,
    edges: Vec<Edge>,
    marks: Vec<u8>,
    /// The deepest nesting under each node, and the edge it goes through.
    depth: Vec<(u32, u32)>,
    /// The walk: a node and the edge it is at.
    stack: Vec<(u32, u32)>,
    /// The chain of the last refusal.
    chain: Vec<DocumentKey>,
}

impl CompositionGraph {
    /// An empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every document and link, keeping the capacity.
    pub fn clear(&mut self) {
        self.keys.clear();
        self.index.clear();
        self.heads.clear();
        self.edges.clear();
        self.chain.clear();
    }

    /// The count of documents.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether the graph holds no document.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The node of `key`, added when new.
    fn node(&mut self, key: DocumentKey) -> u32 {
        let next = to_u32(self.keys.len());
        let node = *self.index.entry(key.0).or_insert(next);
        if node == next {
            self.keys.push(key);
            self.heads.push((NONE, NONE));
        }
        node
    }

    /// Adds the document `key`, without link.
    pub fn add_document(&mut self, key: DocumentKey) {
        self.node(key);
    }

    /// Adds a link of `kind` from `from` to `to`.
    pub fn add_link(&mut self, from: DocumentKey, kind: LinkKind, to: DocumentKey) {
        let from = self.node(from);
        let to = self.node(to);
        let edge = to_u32(self.edges.len());
        self.edges.push(Edge {
            to,
            kind,
            next: NONE,
        });
        let Some(head) = self.heads.get_mut(from as usize) else {
            return;
        };
        match head.1 {
            NONE => *head = (edge, edge),
            last => {
                head.1 = edge;
                if let Some(previous) = self.edges.get_mut(last as usize) {
                    previous.next = edge;
                }
            }
        }
    }

    /// Adds `document` and its links (`each_link`); a document without identity adds nothing.
    pub fn add_links_of(&mut self, document: &Document) {
        let Some(from) = document.key() else {
            return;
        };
        self.add_document(from);
        each_link(document, &mut |link| {
            self.add_link(from, link.kind, link.document);
        });
    }

    /// Checks the documents reached from `root`: no cycle, no nesting of instances deeper
    /// than `max_depth`. One walk in depth, each link followed once.
    pub fn check(
        &mut self,
        root: DocumentKey,
        max_depth: u32,
    ) -> Result<GraphReport, ComposeError> {
        let root = self.node(root);
        self.marks.clear();
        self.marks.resize(self.keys.len(), UNSEEN);
        self.depth.clear();
        self.depth.resize(self.keys.len(), (0, NONE));
        self.stack.clear();
        self.chain.clear();
        self.open(root);
        let mut reached = 0_u32;
        while let Some(&(node, edge)) = self.stack.last() {
            let Some(&Edge { to, .. }) = self.edges.get(edge as usize) else {
                // Every link of the node followed: done, and its depth given to its caller.
                self.stack.pop();
                self.mark(node, DONE);
                reached += 1;
                if let Some(&(caller, through)) = self.stack.last() {
                    self.relax(caller, through, node);
                    self.advance();
                }
                continue;
            };
            match self.marks.get(to as usize).copied().unwrap_or(UNSEEN) {
                UNSEEN => self.open(to),
                OPEN => {
                    self.keep_cycle(to);
                    return Err(ComposeError::Cycle {
                        document: self.key(to),
                        length: to_u32(self.chain.len()),
                    });
                }
                _ => {
                    self.relax(node, edge, to);
                    self.advance();
                }
            }
        }
        let depth = self.depth.get(root as usize).map_or(0, |&(depth, _)| depth);
        if depth > max_depth {
            self.keep_deepest(root, max_depth);
            return Err(ComposeError::DepthExceeded {
                document: self.chain.last().copied().unwrap_or(self.key(root)),
                max_depth,
            });
        }
        Ok(GraphReport {
            documents: reached,
            depth,
        })
    }

    fn open(&mut self, node: u32) {
        self.mark(node, OPEN);
        let first = self
            .heads
            .get(node as usize)
            .map_or(NONE, |&(first, _)| first);
        self.stack.push((node, first));
    }

    fn mark(&mut self, node: u32, mark: u8) {
        if let Some(slot) = self.marks.get_mut(node as usize) {
            *slot = mark;
        }
    }

    /// Moves the node on top of the walk to its next link.
    fn advance(&mut self) {
        if let Some(top) = self.stack.last_mut() {
            top.1 = self
                .edges
                .get(top.1 as usize)
                .map_or(NONE, |edge| edge.next);
        }
    }

    /// Takes in the depth of `to`, reached from `node` by `edge`: an instance adds a level,
    /// an inclusion none.
    fn relax(&mut self, node: u32, edge: u32, to: u32) {
        let level = self
            .edges
            .get(edge as usize)
            .map_or(0, |edge| u32::from(edge.kind == LinkKind::Instance));
        let below = self.depth.get(to as usize).map_or(0, |&(depth, _)| depth);
        let depth = below.saturating_add(level);
        if let Some(slot) = self.depth.get_mut(node as usize)
            && depth > slot.0
        {
            *slot = (depth, edge);
        }
    }

    /// The chain of the last refusal of `check`: the documents of a cycle, the one met again
    /// at both ends; or those of a nesting too deep, from the document checked down to the
    /// first source past the bound.
    pub fn chain(&self) -> &[DocumentKey] {
        &self.chain
    }

    fn key(&self, node: u32) -> DocumentKey {
        self.keys
            .get(node as usize)
            .copied()
            .unwrap_or(DocumentKey(StableId::from_bits(0)))
    }

    /// Keeps the chain of a cycle: the documents of the walk from `to`, then `to` again.
    fn keep_cycle(&mut self, to: u32) {
        let start = self
            .stack
            .iter()
            .position(|&(node, _)| node == to)
            .unwrap_or(0);
        let walked = self.stack.get(start..).unwrap_or_default();
        self.chain.clear();
        self.chain.extend(
            walked
                .iter()
                .filter_map(|&(node, _)| self.keys.get(node as usize).copied()),
        );
        self.chain.extend(self.keys.get(to as usize).copied());
    }

    /// Keeps the chain of the deepest nesting under `root`, down to the first source whose
    /// instance passes `max_depth`.
    fn keep_deepest(&mut self, root: u32, max_depth: u32) {
        self.chain.clear();
        let mut node = root;
        let mut level = 0_u32;
        // The deepest edges never loop: the graph has no cycle once checked.
        for _ in 0..=self.keys.len() {
            self.chain.extend(self.keys.get(node as usize).copied());
            if level > max_depth {
                break;
            }
            let Some(&(_, edge)) = self.depth.get(node as usize) else {
                break;
            };
            let Some(next) = self.edges.get(edge as usize) else {
                break;
            };
            level += u32::from(next.kind == LinkKind::Instance);
            node = next.to;
        }
    }
}
