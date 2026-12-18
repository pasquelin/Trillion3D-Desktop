# ecs — amendement 25, suite 4
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

Esquisse de l'ajout au §4 (point 2) :

```rust
impl World {
    /// A new version of the world's own settings, at the boundary (step 1c, no node running).
    pub fn apply_rules(&mut self, rules: &EcsRules) -> Result<RulesApplied, EcsError>; // amendment 25 point 31 (b)
    /// The step period and backlog the track now runs at (its rate changed at the service lot).
    pub fn apply_step_facts(&mut self, step: NanoDuration, max_backlog_ticks: u32)
        -> Result<RulesApplied, EcsError>; // point 33 (a): the room of the log, grown at the boundary, may be refused
    /// The mode of authority received by the settings that waits for no graph to be bound: one
    /// field read, the status of the world never built (point 34 (c)).
    pub fn authority_check_waiting(&self) -> Option<AuthorityCheck>;
}
pub struct RulesApplied { pub now: RuleFields, pub next_step: RuleFields,
                          pub new_archetypes: RuleFields, pub at_reload: RuleFields,
                          pub at_graph_reload: RuleFields /* point 31 (c): the mode of authority that waits */ }
pub struct RuleFields(/* one bit per field of EcsRules */);
impl EcsRules { pub fn from_settings(values: &EcsSettings, facts: EcsFacts) -> Self; }
// EcsError gains: RulesOutOfRange { setting: &'static str, value: f64, min: f64, max: f64 } (ecs.rules_out_of_range; point 33 (b))
//                  WindowOutOfRange { setting: &'static str, value: BoundValue, min: BoundValue, max: BoundValue }, the same code: the window a
//                  reader of the log asks, out of the range of a request; it names the setting as point 33 (c) asks (point 34 (j))
```

Réglages ajoutés au §9 (`machine = none`, portée moteur, projet) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Prise d'effet |
|---------|------|-------------------|--------|-------|---------------|
| `ecs.chunk.unread_l1d_bytes` | entier | 32 Kio (l'ancien `L1D_UNKNOWN_BYTES`, sa raison au §9) | 4 Kio à 1 Mio | octets | archétypes créés ensuite |
| `ecs.log.memory_fraction` | réel | 1/1 024 (règle de `ecs.log.max_bytes`) | 1/65 536 à 1/16 | part de la mémoire permise | immédiat |
| `ecs.log.derived_floor_bytes` | entier | 1 Mio | 1 Mio à 4 Gio (point 22 : les bornes de `ecs.log.max_bytes`) | octets | immédiat |
| `ecs.log.derived_cap_bytes` | entier | 256 Mio | 1 Mio à 4 Gio ; refusé sous le plancher (REG-6) | octets | immédiat |
| `ecs.log.retained_backlog_factor` | entier | 2 (règle `auto` de `ecs.log.retained_ticks`) | 1 à 16 | fois `frame.sim.max_backlog_ticks` | immédiat |
| `ecs.deferred.reference_depth` | entier, build | 16 (amendement 23 point 13, constante `Setting default`) ; borne aussi, dans toute marche des références, les valeurs imbriquées : au-delà de 31 × (1 + la profondeur), 527 au défaut, la valeur est refusée (amendement 42 (b)) | 1 à 32 (point 23) | niveaux | build (`T3DD_ECS_DEFERRED_REFERENCE_DEPTH`) |
| `reflect.pattern.program_capacity` | entier, build | 256 (amendement 5 point 6) ; lu par la dérivation seulement : il borne la compilation d'un motif, rien à l'exécution n'en dépend | 16 à 4 096 (accordé par l'amendement 31 point 46) | instructions | build (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`) ; amendement 31 point 36 : `interval_capacity`, `kept_on_stack` et `stack_room_bytes` sont retirés |

