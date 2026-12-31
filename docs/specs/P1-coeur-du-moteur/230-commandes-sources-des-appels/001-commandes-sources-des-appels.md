# 230 — `commandes-sources`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : neuf (2026-11-30, 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md [`003-commandes-architecture.md` §3.1.2](../007-commandes-et-pilotage/003-commandes-architecture.md) ; sur le chemin de la première fenêt

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-sources`
- **Contenu** : **neuf (2026-11-30, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`003-commandes-architecture.md` §3.1.2](../007-commandes-et-pilotage/003-commandes-architecture.md) ; sur le chemin de la première fenêtre)** : `Registry::take_source_number`, le registre donne les numéros de source, jamais deux fois le même
- **Fichiers possédés** : `crates/t3dd_command/src/registry.rs`
- **Dépend de** : `commandes-L1` ; aucun autre : aucun lot ouvert ne tient `registry.rs` ; `commandes-L15`, pas lancé, qui y écrit `RegistryBuilder::admin_switched`, part après sa fusion
- **Critère de fin** : `source_numbers_never_come_twice`
- **Tests et bancs portés** : tests de la crate ; **2026-11-30 : premier tour de relecture complète propre** ; son nettoyage se vérifie et le lot reprend `develop`, puis conformité finale et contrôle complet ; **fusionné le 2026-11-30 (`45d0ebfa`)** : un tour de relecture complète (propre), conformité finale conforme (sa retouche faite : le compteur privé au registre ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`003-commandes-architecture.md` §3.1.2](../007-commandes-et-pilotage/003-commandes-architecture.md)), contrôle complet passé sur `1e53158f`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
