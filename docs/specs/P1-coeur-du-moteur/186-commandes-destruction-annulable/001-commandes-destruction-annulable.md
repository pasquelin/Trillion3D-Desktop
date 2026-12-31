# 186 — `commandes-destruction-annulable`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : une commande destructrice dit son retour (way_back) ou porte la marque « ne peut pas être 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-destruction-annulable`
- **Contenu** : une commande destructrice dit son retour (`way_back`) ou porte la marque « ne peut pas être annulée » ; `check_decl` refuse celle qui n'a ni l'un ni l'autre ; les copies gardées par groupe, avec leur ordre ; `backup.list`, `backup.restore {group}` ; `StorageReads::facts` et `set_aside` ; l'accord d'une personne pour ce qui perd son travail, jamais donné à l'avance (DEC-270, DEC-274)
- **Reçu de la spec 189** : `memory.pressure.simulate` déclarée destructrice, avec `undone_by = result` ; un champ de `Plan` pour les octets rendus, rempli par `memory.trim`, et l'essai `unmarked_commands_replace_nothing` (`014-core-surface-de-commande.md` §9)
- **Fichiers possédés** : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`021-commandes-decoupage-en-lots.md` §14](../007-commandes-et-pilotage/021-commandes-decoupage-en-lots.md) (la liste complète) ; des lignes de `t3dd_settings` par exception ; par exception, pour ces seules lignes, le fichier des commandes de `crates/t3dd_link` (la marque de `link.connection.close`, le retour de `link.connection.set_grants`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`003-commandes-architecture.md` §3.1.2](../007-commandes-et-pilotage/003-commandes-architecture.md))
- **Dépend de** : `commandes-L3`, `L13`, `L14`, `L15` fusionnés ; aucun lot ouvert sur les fichiers de `t3dd_settings`
- **Critère de fin** : `tools/check.sh` et les essais nommés au point 74 (`loss_needs_a_person_even_when_granted`, `loss_never_approved_by_an_agent` compris)
- **Tests et bancs portés** : point 74

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
