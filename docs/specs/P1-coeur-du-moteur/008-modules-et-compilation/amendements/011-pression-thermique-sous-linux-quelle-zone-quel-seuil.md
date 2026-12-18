# Pression thermique sous Linux : quelle zone, quel seuil

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 11 de cette spec.

Ce que le troisième tour de relecture de LT2b a trouvé dans la règle du amendement [`010-pression-thermique-sous-linux-quel-point-compte`](010-pression-thermique-sous-linux-quel-point-compte.md).

1. **Quelle zone, quel seuil.** Sur les puces ARM pilotées par le régulateur de puissance du noyau, le premier point `passive` (celui où le régulateur se met en route, déjà en réduisant la puissance) n'a pas d'appareil rattaché ; seul le second en a un. Une zone est donc retenue dès qu'un de ses points `passive` a un appareil rattaché, et elle se compare alors au point `passive` le plus bas de la zone, rattaché ou non. Les zones sans aucun rattachement (`x86_pkg_temp`, `int340x`, `iwlwifi`) restent écartées. Un téléphone refroidi par un programme hors du noyau, sans rattachement, donne « non lue », et le résultat le dit.
