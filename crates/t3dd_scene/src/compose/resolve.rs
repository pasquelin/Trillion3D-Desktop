//! The resolution of a document (docs/design/scene.md §3.9, §3.10, §3.12 step 5): one walk
//! in depth, parents first, of the document, its inclusions and the compositions of its
//! instances, each source read where it is open, never copied. The walk is iterative: no
//! depth of hierarchy or of nesting can overflow the stack of the thread. An override is
//! aimed, as it is met, at the final identity of its target; each object takes the
//! overrides aimed at it in one lookup. What does not apply is kept and said.

use core::fmt::Write as _;

use t3dd_base::StableId;
use t3dd_collections::{FastMap, FastSet};
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::compose::ComposeError;
use crate::compose::codes;
use crate::compose::keys::{has_settings, includes, is_projected_occurrence, variant_overrides};
use crate::compose::links::LinkKind;
use crate::compose::overrides::{
    DecodeSink, NONE, OrphanReason, OverrideEntry, OverrideKind, OverrideState, Span, field_path,
    read_override, target_id, write_decode_item,
};
use crate::compose::resolution::{
    CompositionSources, MissingEntry, NumberedIds, ObjectEntry, Resolution,
};
use crate::document::{Document, DocumentKey, ObjectSlot, OverrideTable};
use crate::format::syntax::{DocumentClass, DocumentFormat, LoadMode};
use crate::format::{ReadContext, ReadReport, RecordReader, SourceSpot};
use crate::identity::derived_id;
use crate::index::codes as index_codes;
use crate::migrate::MigrationRegistry;

/// The bounds of a resolution, from the settings of the scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResolveLimits {
    /// The deepest nesting of instances (`scene.composition.max_depth`).
    pub max_depth: u32,
}

/// What a resolution reads.
#[derive(Clone, Copy)]
pub struct ResolveContext<'a> {
    /// The open documents: the one resolved, its sources and its inclusions.
    pub sources: &'a dyn CompositionSources,
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules: the value of an override carries the
    /// version of its type, and is brought up by them.
    pub migrations: &'a MigrationRegistry,
    /// The bounds.
    pub limits: ResolveLimits,
    /// The deferred objects to resolve all the same, by final identity: those projected on
    /// demand.
    pub expanded: &'a [StableId],
}

/// A document walked under a chain of instances.
#[derive(Clone, Copy, Debug)]
struct Scope {
    document: u32,
    chain: (u32, u32),
    /// The parent of its roots in the resolution: its instance, or the parent of the roots
    /// of the document that includes it.
    root_parent: u32,
}

/// Where an override is met: its instance, the document it is written in, the chain the
/// composition is seen through, whether a variant gives it, whether its source is open.
#[derive(Clone, Copy, Debug)]
struct OverridePlace {
    owner: u32,
    document: u32,
    chain: (u32, u32),
    variant: bool,
    source_missing: bool,
}

/// A step of the walk.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// Begins a scope: its roots, then its inclusions.
    Scope(u32),
    /// Ends a scope: its document leaves the chain of the open ones.
    EndScope,
    /// The rest of a list of siblings: the next one, under a parent of the resolution.
    Siblings {
        scope: u32,
        next: ObjectSlot,
        parent: u32,
    },
    /// One object, without its siblings: an object of a document added under an object of a
    /// composition, once that object is met (`added`), or left a root when it never is.
    Object {
        scope: u32,
        slot: ObjectSlot,
        parent: u32,
        added: bool,
    },
    /// An inclusion of the document of a scope.
    Include { scope: u32, key: DocumentKey },
    /// The composition of an instance, the object at `object` of the resolution.
    Instance {
        scope: u32,
        object: u32,
        slot: ObjectSlot,
    },
}

/// The resolver: its buffers keep their capacity from one resolution to the next.
#[derive(Default)]
pub struct Resolver {
    frames: Vec<Frame>,
    scopes: Vec<Scope>,
    /// The documents of the scopes open, from the one resolved.
    active: Vec<u32>,
    /// The first override aimed at each final identity not yet met.
    pending: FastMap<StableId, u32>,
    gathered: Vec<u32>,
    ids: Vec<StableId>,
    included: FastSet<StableId>,
    said_settings: FastSet<u32>,
    text: String,
    reader: RecordReader,
    report: ReadReport,
    keys: Vec<(ComponentKey, bool)>,
    /// The chain of the last refusal.
    chain: Vec<DocumentKey>,
    /// The objects added under an object of a composition, each waiting for it: by the
    /// identity they wait for, the first of a list in `waiting_list`.
    waiting: FastMap<StableId, u32>,
    /// Each object waiting: its scope, its slot, the identity it waits for, the next waiting
    /// for the same.
    waiting_list: Vec<Waiting>,
}

/// An object waiting for its parent, an object of a composition.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    scope: u32,
    slot: ObjectSlot,
    parent: StableId,
    next: u32,
}

impl Resolver {
    /// A resolver with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// The chain of the last refusal of `resolve`: the documents of a cycle, the one met
    /// again at both ends; or those of a nesting too deep, from the document resolved down to
    /// the source past the bound.
    pub fn chain(&self) -> &[DocumentKey] {
        &self.chain
    }

    /// Resolves the document `root` into `out` (emptied first). A source that is not open
    /// leaves its instance empty, said; a composition that contains itself, or nested deeper
    /// than the bound, is refused, its chain kept (`chain`).
    pub fn resolve(
        &mut self,
        root: DocumentKey,
        context: &ResolveContext<'_>,
        out: &mut Resolution,
    ) -> Result<(), ComposeError> {
        out.clear();
        self.frames.clear();
        self.scopes.clear();
        self.active.clear();
        self.pending.clear();
        self.included.clear();
        self.said_settings.clear();
        self.chain.clear();
        self.waiting.clear();
        self.waiting_list.clear();
        let document = context
            .sources
            .document(root)
            .ok_or(ComposeError::DocumentNotFound(root))?;
        let mut documents = vec![document];
        register(out, root);
        self.included.insert(root.0);
        self.scopes.push(Scope {
            document: 0,
            chain: (0, 0),
            root_parent: NONE,
        });
        self.frames.push(Frame::Scope(0));
        let mut walk = Walk {
            resolver: self,
            context,
            documents: &mut documents,
            out,
        };
        walk.run()?;
        self.decode(context, out);
        self.settle(&documents, out);
        Ok(())
    }

    /// Decodes the values of the overrides that apply, in one reading through the reader of
    /// the format: each in an object of its own, its type at the version it carries.
    fn decode(&mut self, context: &ResolveContext<'_>, out: &mut Resolution) {
        self.text.clear();
        self.text.push_str("format = \"");
        DocumentFormat::current(DocumentClass::Scene).write_text(&mut self.text);
        self.text.push_str("\"\nobject = [\n");
        let mut any = false;
        for (rank, entry) in out.overrides.iter().enumerate() {
            let decoded = matches!(entry.kind, OverrideKind::Field | OverrideKind::AddComponent);
            if decoded && entry.state == OverrideState::Applied {
                any = true;
                write_decode_item(
                    rank,
                    entry.kind,
                    out.text(entry.component),
                    out.text(entry.field),
                    out.text(entry.value),
                    &mut self.text,
                );
            }
        }
        self.text.push_str("]\n");
        if any {
            let Resolution {
                overrides,
                values,
                value_refs,
                value_ref_numbers,
                ..
            } = out;
            let mut refs = NumberedIds {
                ids: value_refs,
                numbers: value_ref_numbers,
            };
            let mut read = ReadContext {
                types: context.types,
                migrations: context.migrations,
                entities: &mut refs,
            };
            let mut sink = DecodeSink {
                overrides,
                values,
                types: context.types,
                current: None,
            };
            self.report.clear();
            // A text that cannot be read at all leaves every value undecoded: said below.
            let _ = self
                .reader
                .read(&self.text, &mut read, &mut sink, &mut self.report);
        }
        // What names a type without a value: a component removed.
        for at in 0..out.overrides.len() {
            let Some(entry) = out.overrides.get(at).copied() else {
                continue;
            };
            if entry.state != OverrideState::Applied {
                continue;
            }
            let (key, path) = match entry.kind {
                OverrideKind::Field => {
                    let key = entry.key;
                    let path = key
                        .and_then(|key| context.types.decl(key).ok())
                        .and_then(|decl| field_path(decl.desc, out.text(entry.field)));
                    (key, path.ok_or(OrphanReason::FieldMissing))
                }
                OverrideKind::AddComponent => (entry.key, Ok(entry.path)),
                OverrideKind::RemoveComponent => {
                    let name = type_name(out.text(entry.component));
                    (context.types.type_by_name(name).ok(), Ok(entry.path))
                }
                OverrideKind::RemoveObject | OverrideKind::Parent => continue,
            };
            if let Some(found) = out.overrides.get_mut(at) {
                match (key, path) {
                    (None, _) => found.state = OverrideState::Unreadable,
                    (Some(key), Ok(path)) => {
                        found.key = Some(key);
                        found.path = path;
                    }
                    (Some(_), Err(reason)) => found.state = OverrideState::Orphaned(reason),
                }
            }
        }
    }

    /// Says, on each object, which overrides find no component to apply to; then what the
    /// resolution leaves: overrides orphaned, sources missing.
    fn settle(&mut self, documents: &[&Document], out: &mut Resolution) {
        for index in 0..out.objects.len() {
            let Some(entry) = out.objects.get(index).copied() else {
                continue;
            };
            if entry.applied.0 == entry.applied.1 {
                continue;
            }
            let Some(&document) = documents.get(entry.document as usize) else {
                continue;
            };
            self.keys.clear();
            self.keys
                .extend(document.component_keys(entry.origin).map(|key| (key, true)));
            for rank in entry.applied.0..entry.applied.1 {
                let Some(&at) = out.applied.get(rank as usize) else {
                    continue;
                };
                let Some(found) = out.overrides.get_mut(at as usize) else {
                    continue;
                };
                let (Some(key), OverrideState::Applied) = (found.key, found.state) else {
                    continue;
                };
                let present = self
                    .keys
                    .iter()
                    .find(|(known, _)| *known == key)
                    .is_some_and(|&(_, present)| present);
                let now = match found.kind {
                    OverrideKind::AddComponent => true,
                    OverrideKind::RemoveComponent | OverrideKind::Field if !present => {
                        found.state = OverrideState::Orphaned(OrphanReason::ComponentMissing);
                        continue;
                    }
                    OverrideKind::RemoveComponent => false,
                    _ => continue,
                };
                match self.keys.iter_mut().find(|(known, _)| *known == key) {
                    Some(slot) => slot.1 = now,
                    None => self.keys.push((key, now)),
                }
            }
        }
        // One remark per instance whose overrides are orphaned.
        let mut at = 0;
        while let Some(first) = out.overrides.get(at).copied() {
            let mut orphaned = 0_u32;
            let mut end = at;
            while let Some(entry) = out.overrides.get(end) {
                if entry.owner != first.owner {
                    break;
                }
                orphaned += u32::from(matches!(entry.state, OverrideState::Orphaned(_)));
                end += 1;
            }
            if orphaned > 0
                && let Some(owner) = out.objects.get(first.owner as usize)
            {
                self.text.clear();
                let _ = write!(self.text, "{}: {orphaned}", owner.id);
                out.remarks
                    .add(codes::OVERRIDES_ORPHANED, spot(owner.id), &self.text);
            }
            at = end;
        }
        for rank in 0..out.missing.len() {
            let Some(missing) = out.missing.get(rank).copied() else {
                continue;
            };
            self.text.clear();
            let _ = write!(self.text, "{}", missing.document.0);
            if let Some(hint) = missing.hint {
                let _ = write!(self.text, " ({})", out.text(hint));
            }
            let object = missing.instance;
            out.remarks.add(
                index_codes::DOCUMENT_NOT_FOUND,
                SourceSpot {
                    object,
                    ..SourceSpot::default()
                },
                &self.text,
            );
        }
    }
}

/// A walk of a resolution: the resolver, what it reads, the documents met, the output.
struct Walk<'w, 'a> {
    resolver: &'w mut Resolver,
    context: &'w ResolveContext<'a>,
    documents: &'w mut Vec<&'a Document>,
    out: &'w mut Resolution,
}

impl<'a> Walk<'_, 'a> {
    fn run(&mut self) -> Result<(), ComposeError> {
        loop {
            while let Some(frame) = self.resolver.frames.pop() {
                self.step(frame)?;
            }
            // The objects whose parent never came: roots of their scope, as a document
            // projects an object whose parent it does not hold.
            if self.resolver.waiting.is_empty() {
                return Ok(());
            }
            let Resolver {
                waiting,
                waiting_list,
                frames,
                scopes,
                ..
            } = &mut *self.resolver;
            for left in waiting_list.iter().rev() {
                if waiting.contains_key(&left.parent) {
                    let parent = scopes
                        .get(left.scope as usize)
                        .map_or(NONE, |scope| scope.root_parent);
                    frames.push(Frame::Object {
                        scope: left.scope,
                        slot: left.slot,
                        parent,
                        added: false,
                    });
                }
            }
            waiting.clear();
        }
    }

    fn step(&mut self, frame: Frame) -> Result<(), ComposeError> {
        match frame {
            Frame::Scope(scope) => self.begin_scope(scope),
            Frame::EndScope => {
                self.resolver.active.pop();
            }
            Frame::Siblings {
                scope,
                next,
                parent,
            } => {
                let document = self.document_of(scope);
                if let Some(following) = document.and_then(|document| document.sibling_after(next))
                {
                    self.resolver.frames.push(Frame::Siblings {
                        scope,
                        next: following,
                        parent,
                    });
                }
                if !self.hold(scope, next) {
                    self.visit(scope, next, parent, false);
                }
            }
            Frame::Object {
                scope,
                slot,
                parent,
                added,
            } => self.visit(scope, slot, parent, added),
            Frame::Include { scope, key } => self.include(scope, key)?,
            Frame::Instance {
                scope,
                object,
                slot,
            } => self.instance(scope, object, slot)?,
        }
        Ok(())
    }

    /// Holds a root of the document of `scope` whose parent is not in that document: an object
    /// added under an object of a composition, which waits for it (amendment 14 point 4).
    /// Only where the document is seen as it is (no chain of instances): there, the parent it
    /// writes is the final identity it waits for. Whether it is taken here: placed under its
    /// parent already met, or held until it is.
    fn hold(&mut self, at: u32, slot: ObjectSlot) -> bool {
        let (Some(scope), Some(document)) = (self.scope(at), self.document_of(at)) else {
            return false;
        };
        if scope.chain.0 != scope.chain.1 || document.parent(slot).is_some() {
            return false;
        }
        let Some(parent) = document
            .written_parent(slot)
            .filter(|&parent| document.find(parent).is_none())
        else {
            return false;
        };
        // Its parent already met: under it at once.
        if let Some(&index) = self.out.by_id.get(&parent) {
            self.visit(at, slot, index, true);
            return true;
        }
        let next = u32::try_from(self.resolver.waiting_list.len()).unwrap_or(NONE);
        let previous = self.resolver.waiting.insert(parent, next).unwrap_or(NONE);
        self.resolver.waiting_list.push(Waiting {
            scope: at,
            slot,
            parent,
            next: previous,
        });
        true
    }

    fn scope(&self, scope: u32) -> Option<Scope> {
        self.resolver.scopes.get(scope as usize).copied()
    }

    fn document_of(&self, scope: u32) -> Option<&'a Document> {
        let scope = self.scope(scope)?;
        self.documents.get(scope.document as usize).copied()
    }

    /// The roots of the document of `scope`, then its inclusions; settings of a document
    /// other than the one resolved are said, once.
    fn begin_scope(&mut self, at: u32) {
        let Some(scope) = self.scope(at) else {
            return;
        };
        let Some(document) = self.document_of(at) else {
            return;
        };
        self.resolver.active.push(scope.document);
        if scope.document != 0
            && has_settings(document.head())
            && self.resolver.said_settings.insert(scope.document)
        {
            let key = document.key().map(|key| key.0);
            self.resolver.text.clear();
            if let Some(key) = key {
                let _ = write!(self.resolver.text, "{key}");
            }
            self.out.remarks.add(
                codes::SETTINGS_IGNORED,
                SourceSpot::default(),
                &self.resolver.text,
            );
        }
        self.resolver.frames.push(Frame::EndScope);
        for (key, _) in includes(document.head()).rev() {
            self.resolver.frames.push(Frame::Include { scope: at, key });
        }
        if let Some(first) = document.children(None).next() {
            self.resolver.frames.push(Frame::Siblings {
                scope: at,
                next: first,
                parent: scope.root_parent,
            });
        }
    }

    /// Puts the object `slot` of the document of `scope` in the resolution, under `parent`,
    /// with the overrides aimed at it; then its children, after the composition of an
    /// instance, then the objects added under it. `added`: it is itself one of these.
    fn visit(&mut self, at: u32, slot: ObjectSlot, parent: u32, added: bool) {
        let (Some(scope), Some(document)) = (self.scope(at), self.document_of(at)) else {
            return;
        };
        let Some(origin_id) = document.id(slot) else {
            return;
        };
        if !is_projected_occurrence(document, slot) {
            return;
        }
        let id = {
            let chain = self.out.chain(scope.chain);
            if chain.is_empty() {
                origin_id
            } else {
                derived_id(chain, origin_id)
            }
        };
        if document.load(slot) == LoadMode::Deferred && !self.context.expanded.contains(&id) {
            self.out.deferred.push(id);
            return;
        }
        if self.gather(id) {
            return;
        }
        let index = u32::try_from(self.out.objects.len()).unwrap_or(NONE);
        let start = u32::try_from(self.out.applied.len()).unwrap_or(NONE);
        for &found in &self.resolver.gathered {
            if let Some(entry) = self.out.overrides.get_mut(found as usize) {
                entry.state = OverrideState::Applied;
            }
        }
        self.out.applied.extend_from_slice(&self.resolver.gathered);
        let end = u32::try_from(self.out.applied.len()).unwrap_or(NONE);
        let next_same_origin = self
            .out
            .by_origin
            .insert((scope.document, origin_id), index)
            .unwrap_or(NONE);
        let instance = document.instance_of(slot).is_some();
        self.out.objects.push(ObjectEntry {
            id,
            origin_id,
            origin: slot,
            parent,
            document: scope.document,
            chain: scope.chain,
            applied: (start, end),
            next_same_origin,
            instance,
        });
        if added {
            self.out.added.push(index);
        }
        if *self.out.by_id.entry(id).or_insert(index) != index {
            self.out.collisions += 1;
        }
        // Pushed first, walked last: the objects added under it, in the order they came.
        if !self.resolver.waiting.is_empty() {
            let mut next = self.resolver.waiting.remove(&id).unwrap_or(NONE);
            while let Some(&waiting) = self.resolver.waiting_list.get(next as usize) {
                self.resolver.frames.push(Frame::Object {
                    scope: waiting.scope,
                    slot: waiting.slot,
                    parent: index,
                    added: true,
                });
                next = waiting.next;
            }
        }
        if let Some(first) = document.children(Some(slot)).next() {
            self.resolver.frames.push(Frame::Siblings {
                scope: at,
                next: first,
                parent: index,
            });
        }
        if instance {
            self.resolver.frames.push(Frame::Instance {
                scope: at,
                object: index,
                slot,
            });
        }
    }

    /// Takes the overrides aimed at `id`, the weakest first, into `gathered`; whether one of
    /// them removes the object, which is then left out with everything under it.
    fn gather(&mut self, id: StableId) -> bool {
        let gathered = &mut self.resolver.gathered;
        gathered.clear();
        // Most objects are reached by no override: no lookup once none is left.
        if self.resolver.pending.is_empty() {
            return false;
        }
        let mut next = self.resolver.pending.remove(&id).unwrap_or(NONE);
        while let Some(entry) = self.out.overrides.get(next as usize) {
            gathered.push(next);
            next = entry.next;
        }
        let overrides = &self.out.overrides;
        // The deeper instance is the weaker; a variant is weaker than its instance; then in
        // the order met.
        gathered.sort_unstable_by_key(|&at| {
            overrides.get(at as usize).map_or((0, false, at), |entry| {
                (u32::MAX - entry.level, !entry.variant, at)
            })
        });
        let removed = gathered.iter().any(|&at| {
            overrides
                .get(at as usize)
                .is_some_and(|entry| entry.kind == OverrideKind::RemoveObject)
        });
        if removed {
            for &at in gathered.iter() {
                if let Some(entry) = self.out.overrides.get_mut(at as usize) {
                    entry.state = if entry.kind == OverrideKind::RemoveObject {
                        OverrideState::Applied
                    } else {
                        OverrideState::Orphaned(OrphanReason::TargetRemoved)
                    };
                }
            }
        }
        removed
    }

    /// Opens the scope of an inclusion: the same chain, its roots beside the roots of the
    /// document that includes it. A document included twice under one chain is walked once.
    fn include(&mut self, at: u32, key: DocumentKey) -> Result<(), ComposeError> {
        let Some(scope) = self.scope(at) else {
            return Ok(());
        };
        let mark = {
            let chain = self.out.chain(scope.chain);
            if chain.is_empty() {
                key.0
            } else {
                derived_id(chain, key.0)
            }
        };
        self.refuse_cycle(key)?;
        if !self.resolver.included.insert(mark) {
            return Ok(());
        }
        let Some(document) = self.context.sources.document(key) else {
            let hint = self
                .document_of(at)
                .and_then(|document| {
                    includes(document.head())
                        .find(|&(found, _)| found == key)
                        .and_then(|(_, hint)| hint)
                })
                .map(|hint| self.out.store(hint));
            self.out.missing.push(MissingEntry {
                kind: LinkKind::Include,
                document: key,
                hint,
                instance: None,
            });
            return Ok(());
        };
        let index = self.document_index(key, document);
        let scope = Scope {
            document: index,
            ..scope
        };
        self.push_scope(scope);
        Ok(())
    }

    /// Opens the scope of the composition of the instance at `object`, after its overrides
    /// and those of the variant it chooses are aimed at their targets.
    fn instance(&mut self, at: u32, object: u32, slot: ObjectSlot) -> Result<(), ComposeError> {
        let (Some(scope), Some(document)) = (self.scope(at), self.document_of(at)) else {
            return Ok(());
        };
        let Some(link) = document.instance_of(slot) else {
            return Ok(());
        };
        let source = link.document;
        let Some(origin_id) = document.id(slot) else {
            return Ok(());
        };
        // The chain of the composition: the instance's, then the instance itself.
        let start = u32::try_from(self.out.chains.len()).unwrap_or(NONE);
        self.out
            .chains
            .extend_from_within(scope.chain.0 as usize..scope.chain.1 as usize);
        self.out.chains.push(origin_id);
        let chain = (start, u32::try_from(self.out.chains.len()).unwrap_or(NONE));
        let depth = chain.1 - chain.0;
        if depth > self.context.limits.max_depth {
            self.keep_chain(0, source);
            return Err(ComposeError::DepthExceeded {
                document: source,
                max_depth: self.context.limits.max_depth,
            });
        }
        self.refuse_cycle(source)?;
        let found = self.context.sources.document(source);
        let source_index = found.map(|found| self.document_index(source, found));
        let place = OverridePlace {
            owner: object,
            document: scope.document,
            chain,
            variant: false,
            source_missing: found.is_none(),
        };
        for table in document.overrides(slot) {
            self.add_override(table, place);
        }
        match (found, source_index) {
            (Some(found), Some(source_index)) => {
                if let Some(name) = document.variant(slot) {
                    match variant_overrides(found.head(), name) {
                        Some(tables) => {
                            let place = OverridePlace {
                                document: source_index,
                                variant: true,
                                ..place
                            };
                            for table in tables {
                                self.add_override(table, place);
                            }
                        }
                        None => {
                            let id = self.out.objects.get(object as usize).map(|entry| entry.id);
                            self.resolver.text.clear();
                            let _ = write!(self.resolver.text, "{name}");
                            self.out.remarks.add(
                                codes::VARIANT_UNKNOWN,
                                SourceSpot {
                                    object: id,
                                    ..SourceSpot::default()
                                },
                                &self.resolver.text,
                            );
                        }
                    }
                }
                self.push_scope(Scope {
                    document: source_index,
                    chain,
                    root_parent: object,
                });
            }
            _ => {
                let hint = link.hint.map(|hint| self.out.store(hint));
                let instance = self.out.objects.get(object as usize).map(|entry| entry.id);
                self.out.missing.push(MissingEntry {
                    kind: LinkKind::Instance,
                    document: source,
                    hint,
                    instance,
                });
            }
        }
        Ok(())
    }

    /// Records the override `table`, at `place`: aimed at its target, or kept as it cannot
    /// apply.
    fn add_override(&mut self, table: OverrideTable<'_>, place: OverridePlace) {
        let OverridePlace {
            owner,
            document,
            chain,
            variant,
            source_missing,
        } = place;
        let texts = read_override(table);
        let target = texts
            .target
            .and_then(|target| target_id(self.out.chain(chain), target, &mut self.resolver.ids));
        let state = match (texts.kind, target) {
            (None, _) | (_, None) => OverrideState::Unreadable,
            (Some(OverrideKind::Parent), _) => OverrideState::Unsupported,
            (Some(_), Some(_)) if source_missing => OverrideState::SourceMissing,
            (Some(_), Some(_)) => OverrideState::Orphaned(OrphanReason::TargetMissing),
        };
        let at = u32::try_from(self.out.overrides.len()).unwrap_or(NONE);
        let mut next = NONE;
        let target_id = target.unwrap_or(StableId::from_bits(0));
        if state == OverrideState::Orphaned(OrphanReason::TargetMissing) {
            next = self.resolver.pending.insert(target_id, at).unwrap_or(NONE);
        }
        let entry = OverrideEntry {
            owner,
            document,
            level: chain.1 - chain.0,
            variant,
            target_id,
            target: self.store_option(texts.target),
            component: self.store_option(texts.component),
            field: self.store_option(texts.field),
            value: self.store_option(texts.value),
            kind: texts.kind.unwrap_or(OverrideKind::Field),
            state,
            key: None,
            row: 0,
            path: t3dd_base::FieldPath::EMPTY,
            next,
        };
        self.out.overrides.push(entry);
    }

    fn store_option(&mut self, text: Option<&str>) -> Span {
        text.map_or(Span::default(), |text| self.out.store(text))
    }

    fn push_scope(&mut self, scope: Scope) {
        let at = u32::try_from(self.resolver.scopes.len()).unwrap_or(NONE);
        self.resolver.scopes.push(scope);
        self.resolver.frames.push(Frame::Scope(at));
    }

    /// The rank of the document `key` in the resolution, added when new.
    fn document_index(&mut self, key: DocumentKey, document: &'a Document) -> u32 {
        let next = u32::try_from(self.out.documents.len()).unwrap_or(NONE);
        let at = register(self.out, key);
        if at == next {
            self.documents.push(document);
        }
        at
    }

    /// Refuses `key` when it is among the documents of the scopes open: a composition that
    /// would contain itself.
    fn refuse_cycle(&mut self, key: DocumentKey) -> Result<(), ComposeError> {
        let Some(&at) = self.out.document_index.get(&key.0) else {
            return Ok(());
        };
        let Some(from) = self.resolver.active.iter().position(|&open| open == at) else {
            return Ok(());
        };
        self.keep_chain(from, key);
        Err(ComposeError::Cycle {
            document: key,
            length: u32::try_from(self.resolver.chain.len()).unwrap_or(NONE),
        })
    }

    /// Keeps, as the chain of a refusal, the documents of the scopes open from the one at
    /// `from`, then `last`.
    fn keep_chain(&mut self, from: usize, last: DocumentKey) {
        let Resolver { active, chain, .. } = &mut *self.resolver;
        chain.clear();
        chain.extend(
            active
                .get(from..)
                .unwrap_or_default()
                .iter()
                .filter_map(|&open| self.out.documents.get(open as usize).copied()),
        );
        chain.push(last);
    }
}

/// The rank of the document `key` in `out`, added when new.
fn register(out: &mut Resolution, key: DocumentKey) -> u32 {
    let next = u32::try_from(out.documents.len()).unwrap_or(NONE);
    let at = *out.document_index.entry(key.0).or_insert(next);
    if at == next {
        out.documents.push(key);
    }
    at
}

/// The stable name of a type written `<name>@<version>`.
fn type_name(component: &str) -> &str {
    component
        .rsplit_once('@')
        .map_or(component, |(name, _)| name)
}

/// A spot that names an object only.
fn spot(object: StableId) -> SourceSpot {
    SourceSpot {
        object: Some(object),
        ..SourceSpot::default()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_ecs::TypeRegistry;

    use super::*;
    use crate::document::{DocumentLimits, DocumentRead};

    /// The documents of a test, open.
    struct Shelf(Vec<Document>);

    impl CompositionSources for Shelf {
        fn document(&self, key: DocumentKey) -> Option<&Document> {
            self.0.iter().find(|document| document.key() == Some(key))
        }
    }

    fn open(
        text: &str,
        types: &FrozenTypes,
        migrations: &MigrationRegistry,
    ) -> Result<Document, Box<dyn std::error::Error>> {
        let context = DocumentRead {
            types,
            migrations,
            limits: DocumentLimits {
                source_key_max_bytes: 256,
            },
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        Ok(document)
    }

    /// A change of a source reaches the objects that see the object changed, one per
    /// instance, and walks nothing else: not the other objects of the source, not those of
    /// the document resolved.
    #[test]
    fn base_edit_reprojects_only_touched() -> Result<(), Box<dyn std::error::Error>> {
        let types = TypeRegistry::new().freeze()?;
        let migrations = MigrationRegistry::new();
        let mut source = String::from(
            "format = \"t3dd.scene.v1\"\nid = \"00000000000000aa-0000000000000001\"\n",
        );
        for rank in 0..200 {
            write!(
                source,
                "\n[[object]]\nid = \"00000000000000aa-{:016x}\"\norder = \"a{rank:03}\"\n",
                rank + 16
            )?;
        }
        let mut level = String::from(
            "format = \"t3dd.scene.v1\"\nid = \"00000000000000bb-0000000000000001\"\n",
        );
        for rank in 0..3 {
            write!(
                level,
                "\n[[object]]\nid = \"00000000000000bb-{:016x}\"\norder = \"a{rank}\"\ninstance_of = {{ document = \"00000000000000aa-0000000000000001\" }}\n",
                rank + 16
            )?;
        }
        for rank in 0..500 {
            write!(
                level,
                "\n[[object]]\nid = \"00000000000000bb-{:016x}\"\norder = \"b{rank:03}\"\n",
                rank + 64
            )?;
        }
        let shelf = Shelf(vec![
            open(&source, &types, &migrations)?,
            open(&level, &types, &migrations)?,
        ]);
        let source_key = DocumentKey(StableId::from_parts(0xaa, 1));
        let level_key = DocumentKey(StableId::from_parts(0xbb, 1));
        let context = ResolveContext {
            sources: &shelf,
            types: &types,
            migrations: &migrations,
            limits: ResolveLimits { max_depth: 32 },
            expanded: &[],
        };
        let mut out = Resolution::new();
        Resolver::new().resolve(level_key, &context, &mut out)?;
        assert_eq!(out.len(), 3 + 3 * 200 + 500);
        let touched = StableId::from_parts(0xaa, 16 + 123);
        out.steps.set(0);
        let affected: Vec<u32> = out.affected(source_key, touched).collect();
        assert_eq!(affected.len(), 3, "one per instance");
        assert_eq!(out.steps.get(), 3, "nothing else walked");
        for index in affected {
            let object = out.object(index).ok_or("an object")?;
            assert_eq!(object.origin_id(), touched);
            assert_eq!(object.chain().len(), 1);
            assert_eq!(
                object.id(),
                derived_id(object.chain(), touched),
                "seen through its instance"
            );
        }
        // An object of the document resolved is its own origin.
        let own = StableId::from_parts(0xbb, 64 + 7);
        out.steps.set(0);
        assert_eq!(out.affected(level_key, own).count(), 1);
        assert_eq!(out.steps.get(), 1);
        assert_eq!(out.affected(source_key, own).count(), 0);
        Ok(())
    }
}
