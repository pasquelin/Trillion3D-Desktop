# ecs — amendement 24, suite 4
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

Esquisses qui entrent au §4 (signatures seulement) :

```rust
// ---- ecs-L6a: a graph of systems, prepared before it is bound ----
pub struct GraphSlot(pub u8);   // which graph of the world (step, service, resimulation…), chosen by who binds
pub struct SystemSetup<'a> { pub world: WorldId, pub types: &'a FrozenTypes, pub rank: NodeRank, /* phase, rules;
                             ecs-L6b: pub pass: u32, pub resim: bool, pub authority: AuthorityCheck */ }
pub struct GraphSystems { /* by rank: components and resources written, Structural, classes; WorldId; types stamp */ }
impl GraphSystems {                                              // compile time, without the world
    pub fn new(world: WorldId, types: &FrozenTypes) -> Self;
    pub fn add(&mut self, rank: NodeRank, decl: &'static SystemDecl, built: &BuiltSystem) -> Result<(), EcsError>;
    pub fn add_node_writes(&mut self, rank: NodeRank, components: &[ComponentKey], resources: &[ResourceKey])
        -> Result<(), EcsError>;                                 // the exclusive nodes of frame.md that write
    pub fn check(&self) -> Result<(), EcsError>;                 // ecs-L6b: the cosmetic rules over the whole graph
}
impl World {
    /// Out of a step, before storage_binding(): writers SystemId(rank) for Structural nodes, writers no graph names
    /// removed, the written tables of `graph` replaced. StepOpen, BindingOpen, Busy, Full, ecs.bind_wrong_value.
    pub fn prepare_systems(&mut self, graph: GraphSlot, systems: &GraphSystems) -> Result<(), EcsError>;
}
impl NodeSet { pub fn for_graph(graph: GraphSlot, nodes: u32) -> Self; }   // with_capacity(nodes) is GraphSlot(0)
#[diagnostic::on_unimplemented(message = "`{Self}` cannot be compared bit by bit",
                               note = "derive `SameBits` on it, or mark the component `no_same_bits`")]
pub trait SameBits { fn same_bits(&self, other: &Self) -> bool; }       // every field, no short-circuit; floats by to_bits
impl<T: SameBits> TrackedMut<'_, T> { pub fn set_if_changed(&mut self, value: T) -> bool; }       // was T: PartialEq
impl<T: SameBits + Copy> ChunkWrite<'_, T> { /* write_tracked, write_tracked_with: compared by same_bits */ }
// EcsError gains: AccessConflict { system, other } (task.access_conflict), AccessContradiction { system, ty }

// ---- ecs-L6c: new keys for the same types ----
impl World {
    /// Service batch, exclusive; out of a step, no binding, no live share, nothing deferred waiting.
    /// Checks everything and builds the new tables first (an error leaves the world as it was), then only swaps.
    pub fn rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError>;
}
pub enum RekeyRefusal { SharesAlive { shares: u32 }, DeferredPending, LayoutChanged, DeclarationChanged, TypeGone }
pub struct RekeyReport { pub types_kept: u32, pub types_added: u32, pub types_forgotten: u32,
                         pub archetypes: u32, pub log_records: u64 }
pub struct KeyMap { /* old ComponentKey, ResourceKey, EventKey → new; read only */ }
// StructureObserver gains: fn rekeyed(&mut self, map: &KeyMap) {}   (default: nothing)
// EcsError gains: RekeyRefused { ty: Option<&'static str>, reason: RekeyRefusal } (ecs.rekey_refused), TypesChanged
```

