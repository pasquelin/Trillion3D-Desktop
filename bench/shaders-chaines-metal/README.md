# Banc : shaders-chaines-metal

Ce banc mesure la vitesse, sur la carte graphique, des programmes que donne chaque chaîne de
Slang vers Metal. Puis il applique la règle qui choisit la chaîne du moteur.

- Spec : [Shaders : Slang compilés pour Metal](../../docs/specs/P3-rendu-3d-editeur-et-personnages/332-shaders-slang-compiles-pour-metal).
- Choix du mainteneur (2026-12-21) : ce lot mesure la vitesse sur la carte, puis choisit. Le banc
  `prep-shaders-metal` (spec 324) compare les mêmes chaînes sans la carte et ne choisit pas.
- État : écrit, pas encore mesuré.

## Lancer

Depuis la racine du dépôt, sur un Mac, avec `slangc`, `spirv-cross` et les outils de Metal :

```sh
eval "$(cargo xtask call dev.test_shaders.generate --result-text shell_exports)"
cargo run --locked --manifest-path bench/shaders-chaines-metal/Cargo.toml --target-dir target/bench/shaders-chaines-metal -- [--trial] [--output <fichier>]
```

Forme courte, la même mesure par l'outil du dépôt :

```sh
eval "$(cargo xtask call dev.test_shaders.generate --result-text shell_exports)" && cargo xtask call dev.bench.run --arg bench shaders-chaines-metal
```

La première ligne donne la clé publique de la machine. Sans elle, la carte refuse chaque paquet :
le banc s'arrête avant de compiler.

## Ce qui est mesuré

Le programme mesuré emploie la vraie chaîne du moteur (`t3dd_shader_build`) et la vraie couche de
la carte (`t3dd_gpu`, `t3dd_gpu_metal`). Il n'appelle aucun outil lui-même.

| Chaîne | Outils lancés |
|--------|---------------|
| `direct` | `slangc`, qui lance lui-même `metal` |
| `metal_text` | `slangc`, puis `metal` |
| `through_spirv` | `slangc`, `spirv-cross`, puis `metal` |

| Shader | Travail |
|--------|---------|
| `alu` | calcul seul, en boucle |
| `memory` | lectures par rang dans la table des ressources |
| `lights` | lumière d'une matière simple, lue dans un tampon |
| `textured` | lecture d'une texture : compilé, jamais chronométré |

Ces shaders reprennent les travaux `alu`, `bindless` et `material` du banc 324. Ils suivent la
convention de liaison du moteur (`t3dd_binding.slang`), que la couche de la carte demande.

Un échantillon est une soumission de plusieurs calculs à la suite. Son temps va du dépôt à la fin
vue par le processeur. Le résultat donne à côté le temps d'une soumission presque vide. Les chaînes
et les shaders passent par tours, dans un ordre tiré à chaque tour.

## Règle, écrite avant la mesure

1. Une chaîne est admise si elle compile tous les shaders, texture comprise.
2. Ses valeurs sont celles de la première chaîne qui compile le shader, à l'écart réglé près.
3. Pour chaque shader, la part d'une chaîne est sa médiane divisée par la plus basse médiane.
   La part vaut 1 quand la règle du bruit (DEC-103) ne sépare pas les deux.
4. La chaîne choisie a le plus petit produit de ses parts.
5. À produit égal, la chaîne par défaut du moteur gagne. Elle redonne les mêmes octets des mêmes
   sources (EX-4) ; `direct` ne le fait pas (demande 324).

Après le choix, les chaînes perdantes quittent `crates/t3dd_shader_build/src/metal_chain.rs`, et ce
banc quitte le dépôt avec elles : il ne compare plus rien.

## Ce qui n'est pas mesuré

- La chaîne par DXIL et le convertisseur d'Apple : elle attend la question 7.
- Le temps d'une lecture de texture : c'est le même appel de Metal par chaque chaîne.
- L'horloge de la carte : un échantillon se lit par le processeur, du dépôt d'une soumission à sa
  fin vue. La soumission presque vide donne le coût du dépôt.

## Réglages

| Variable | Défaut | Bornes | Sens |
|----------|--------|--------|------|
| `T3DD_SHADER_CHAINS_ELEMENTS` | 262144 | 64 à 4194304, multiple de 64 | éléments écrits par un calcul |
| `T3DD_SHADER_CHAINS_ROUNDS` | 64 | 1 à 4096 | tours de boucle de `alu` et `memory` |
| `T3DD_SHADER_CHAINS_LIGHTS` | 32 | 1 à 4096, et la moitié des éléments au plus | lumières de `lights` |
| `T3DD_SHADER_CHAINS_DISPATCHES` | 16 | 1 à 4096 | calculs d'un échantillon |
| `T3DD_SHADER_CHAINS_SAMPLES` | 101 (essai : 3) | 1 au moins | échantillons gardés |
| `T3DD_SHADER_CHAINS_WARMUP` | 10 (essai : 1) | 0 au moins | tours mis de côté |
| `T3DD_SHADER_CHAINS_WAIT_LIMIT_MS` | 120000 | 1 au moins | attente la plus longue |
| `T3DD_SHADER_CHAINS_SEED` | 20261221 | tout entier | graine des ordres |
| `T3DD_SHADER_CHAINS_GAP_PERMILLE` | 10 | 1 à 1000 | écart admis entre deux chaînes, en millièmes |

Le résultat va dans `bench/resultats/P3/shaders-chaines-metal.json`.
