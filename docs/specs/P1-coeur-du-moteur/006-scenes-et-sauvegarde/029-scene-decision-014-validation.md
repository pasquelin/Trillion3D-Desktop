# scene — amendement 14
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 14 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 (compositions) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le document lit et écrit les clés de composition d'un objet : lectures publiques de `instance_of`, `variant`, `load` et des surcharges ; `Document::set_instance`, `set_override`, `remove_override`, qui rendent ce qu'ils retirent dans un tampon de l'appelant (forme de `Replaced`) et ont leur remise ; écrits par `scene-L3` dans `src/document/**` (exception à la propriété de L2, déjà fusionné) ; le détachement s'applique et s'annule dans L3 (critère « annulable » tenu) | §3.6, §4 |
| 2 | `document::walk` est ouvert à la crate (`pub(crate)`) : les compositions s'en servent, sans copie | §14 |
| 3 | `ComposeError` est `Copy` (`HasErrorCode` l'exige) : la chaîne d'un cycle est rendue par `CompositionGraph::chain()` et `Resolver::chain()`, l'erreur porte le document et la longueur | §4 |
| 4 | forme d'une surcharge : `value` (un champ), `add` (la table du composant entier), `remove = true` (un composant ou un objet) ; `parent` s'applique (**remplacé par l'amendement 21, DEC-264** : ce point la gardait sans l'appliquer, un retrait d'agent que le mainteneur a refusé) ; un objet ajouté sous un objet d'une composition est un objet du document de l'instance dont le parent est l'identité dérivée ; le chemin d'un champ surchargé ne traverse que structures et tuples (sinon la surcharge est orpheline) | §3.6 |
| 5 | code ajouté au §9 : `scene.variant_unknown` (une variante inconnue, signalée une fois par instance) | §9 |
| 6 | sous une instance, les racines de la composition passent d'abord, puis les enfants propres de l'instance ; une référence vers un objet d'un document inclus garde son identité d'origine | §3.6 |
| 7 | un ajout ou un retrait d'objet dans une source n'a pas de mise à jour incrémentale de la résolution dans L3 : `affected()` et `chain()` donnent à L4 de quoi ne projeter que ce qui change | §6, §14 |
| 8 | `scene.documents.capacity`, `scene.documents.limit` et `scene.composition.max_depth` arrivent en paramètres ; leur déclaration revient à L7, comme la reprise des six codes neufs par `signals_have_a_channel` ; L3 ajoute à `state.rs` le champ `DocumentCatalog` de `SceneCatalog` (exception, DEC-234) | §9, §14 |
