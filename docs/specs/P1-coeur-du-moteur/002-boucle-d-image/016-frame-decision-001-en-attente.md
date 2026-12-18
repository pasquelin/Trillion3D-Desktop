# frame — amendement 1
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 1 (2026-11-20, validé par DEC-233)** : le réveil au repos du journal (§3.5), suite de
`core.md` amendement 13, point 9. Quand le conducteur arme le réveil (`arm_idle_wake`, par les crochets de
service de la façade), il pose une barrière complète, puis relit `any_ring_pending()`. S'il reste un
enregistrement, il désarme et ne s'endort pas. Côté écrivain, la marque « en attente » se pose par un échange, et la barrière
n'est posée que quand l'échange rend « pas en attente » (`core.md` amendement 13, point 9). Au repos, aucune
écriture ne reste sans réveil. Le lot du conducteur porte le test d'une écriture faite pendant l'armement.

