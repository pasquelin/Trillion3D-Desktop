# scene — amendement 1
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 1 (2026-11-19, validé par DEC-227)**, après la validation du
2026-11-19 (DEC-225), relevé par le lot `core-L0b` : le §10 disait `winnow` « épinglée dans
`[workspace.dependencies]` ». Aucune crate du moteur ne nomme `winnow` ; une clé qu'aucune crate ne
prend serait refusée par le contrôle des entrées citées (`workspace.md` §15.2). `winnow` est donc
**tenue par `Cargo.lock`** (une seule version, celle que tire `toml_parser`), et `toml_parser` et
`toml_writer` restent épinglées. `toml_parser` garde son option `simd` pour toute crate qui la
reprend, la conformité comprise (`workspace.md`, amendement 2) : Cargo unit les options d'une
crate partagée, et la règle 7 de `prep-scene-formats` l'a retenue. Rien d'autre ne change.

