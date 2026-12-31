# Collections

The crate `t3dd_collections` holds the containers the engine shares: hash tables, interned
names, queues and rings between threads, small containers, sets of bits, content hashes, and
the stable order of a graph. They are written once, here, and every crate uses them.

## Hash tables

Two tables, each where it is the better one. Both are the same open-addressing table with the
values inside it. **Their indices are not stable**: a growth moves every entry. Where stable
indices matter, use a pool and its handles (see
[Arenas, frame buffers and pools](arenas-and-pools.md)).

| Type | Hash | Use it when |
|------|------|-------------|
| `FastMap`, `FastSet` | the fastest hash measured on lookups, without a seed | the engine chooses the keys: handles, names, identifiers |
| `SeededMap`, `SeededSet` | a hash with a seed drawn once at start | another party chooses the keys: the texts of a request, names read from a project or a scene file |

The seed makes it impossible to prepare keys that collide in advance. It is drawn once by the
facade (`install_hash_seed`, `hash_seed_installed`), from the system's entropy wherever the
standard library has a source of it.

On a target with no source (the web), the seed is the same from one run of a build to the next.
The protection does not hold there until the web export gives the engine the browser's entropy.
`unseeded_tables()` counts the seeded tables made before a seed was installed.

A table that faces an attacker who can try and time requests over the network should take the
standard library's `RandomState`, which resists that too, at a higher cost. Those tables live
off the frame.

A table can take an arena as its allocator.

## Interned names

A name is a text kept **once** for the whole process and compared as a 32-bit number.

- `intern(text)` gives a `NameId` (or a `NameError`: `name.too_long`, `name.table_full`). Equal numbers mean equal texts. The number is the rank of the
  text in the table of the process, given at its first interning. It never changes and is never
  given to another text while the process lives.
- `NameId::text()` reads the text **without a lock**: the texts live in an append-only array.
- `find_name(text)` looks a text up. **It never interns it.**
- `NewNames::at_most(limit)` bounds the new names one source adds to the table. `name(text)` gives
  the name of a text. A text already known is not counted. Past the limit, a new text is refused
  (`NewNameError::NoneLeft`) and never interned. A text the table refuses is not counted.
- Names are case-sensitive. A surface that wants case-insensitivity (the terminal) normalises the
  text before interning it.
- The order of `NameId` is the order in which texts were first interned. It changes from one
  launch to the next. For an output that stays the same, sort by text.
- Interning goes through a table split into shards, each under a reader-writer lock. It happens
  at load and while a command is handled, **never in a frame**.

Read the table from a terminal or an agent:

```
name.status {}
name.get {"texts": ["main"]}
name.get {"ids": [0, 1, 2]}
```

`name.status` gives `names` (interned), `text_bytes` and `shards`. `name.get` takes `ids` or
`texts`, one of the two, and answers one entry per item, in order: `id`, `text`, `interned`. It
never interns a name: a text that was never interned answers `interned: false`. Giving both, or
neither, is refused (`invalid_arguments`).

| Setting | Default | Bounds | Takes effect |
|---------|---------|--------|--------------|
| `name.max_bytes` | 255 | 1 to 4096 | next step, for names interned after the change |
| `name.intern_shards` | derived: the power of two at or above the processing units the process may use | 1 to 256 | restart of the program |

| Code | When |
|------|------|
| `name.too_long` | a text longer than `name.max_bytes` was offered as a name; refused, never cut |
| `name.table_full` | every 32-bit name number already names a text |

## Queues and rings between threads

Threads exchange values through three forms. Each has a capacity fixed at creation and **no node
per message**, and none allocates once created.

| Type | Shape | Use |
|------|-------|-----|
| `BoundedQueue<T>` | several producers, one or several consumers | many threads handing work to others |
| `SpscRing<T>` and `SpscConsumer<T>` | one producer, one consumer; wait-free on both sides, lock-free | a real-time thread (the sound) may use either end |
| `SequencedRing<R>` and `RingReader<R>` | one writer, any number of readers | records any thread reads by number, without a lock |

`BoundedQueue::new(capacity)`, `push`, `pop`, `len`, `is_empty`, `is_full`, `capacity`. A `push`
into a full queue gives the value back as `Err(value)`; nothing is lost or blocked.

`SpscRing::new(capacity)` gives the two ends. `push` gives the value back when full. The
consumer has `pop`, `peek`, `len`, `is_empty`, `is_abandoned` and `capacity`. `free_slots` and
`is_abandoned` on the producer tell whether the other end is gone.

`SequencedRing` gives each record a sequence number as it is written. Any thread reads after a
number, without a lock and **without ever waiting for the writer**. When the ring is full, the
oldest record is overwritten, and a reader that comes too late learns it from the numbers. A
record holds no reference, only words (`FixedRecord`). That is what makes a concurrent read safe
without `unsafe`: a reader keeps a copy only if the stamp of the slot is the same whole stamp
before and after the copy. The journal is built on this ring.

## Small containers

- `InlineVec<T, N>`: a vector of fixed capacity `N`, kept in place; it never allocates. Use it
  for a bound of the domain (the two tracks of a pair), never merely to avoid an allocation.
  `push` gives the value back when full. Also `pop`, `swap_remove`, `remove`, `truncate`, `clear`,
  `is_full`, `capacity`, `as_slice`, `as_mut_slice`, `from_slice`.
- `BitSet`: a set of small numbers, one bit each, in words of 64 bits. `insert`, `remove`,
  `contains`, `clear`, `len`, `iter`, and the set operations `union_with`, `intersect_with`,
  `difference_with`, `is_subset` and `is_disjoint`.
- `RankStock`: the ranks of a table of fixed capacity: which cases are free, without a lock.
  `take()` gives a rank or `None` only when every rank is held; `give_back(rank)` returns one.
  It is safe against the reuse of a rank (the ABA problem).
- `doubling_segment(rank, first)`: the place of a rank in a table grown by segments that double,
  written once for every such table.

## Content hashes

`ContentHash` is 256 bits of BLAKE3, the same on every machine. It names a content: the
catalogue of the commands, a scene, an asset. Its text is 64 lowercase hexadecimal digits
(`CONTENT_HASH_TEXT_BYTES`).

- `ContentHash::of(bytes)` hashes a block.
- `ContentHasher::new()`, `update(piece)`, `finish()` hash in pieces, without allocating.
- `write_text`, `parse` read and write the text form.

Changing the algorithm would change every hash already written. That is a change of format, and
it carries a version.

## The stable order of a graph

`stable_order(successors)` gives an order of the nodes of a graph of indices in which each node
comes after the nodes that lead to it. Ties are broken by the smallest place first, so the
same graph always gives the same order. A cycle is refused with `OnCycle`, which names one of
its nodes. `reversed(edges)` reverses the edges. The scheduler's graphs and the steps use it.
It allocates, so it is never used in a frame.

## Entropy

`drawn_bits()` draws a seed (for seeded tables, a session, a process). It never waits and never
fails. `fill_system_bytes(out)` fills secrets, such as the token of a link session, from the
system's own source. On the targets that have none it is refused with `NoEntropy`, never made up.

## Guarantees and limits

- No `unsafe`: the libraries underneath write it, and the ring of numbered reads is made of
  atomic words.
- The queues and rings never allocate after their creation and have no node per message.
- Interning is off the frame. Reading the text of a name is lock-free and may be done anywhere.
- A hash table's indices move when it grows.
- A seeded table protects against prepared collisions only where the system gives entropy.

## Code

`crates/t3dd_collections/src/`: `hash.rs`, `names.rs`, `queue.rs`, `spsc.rs`, `sequenced.rs`,
`inline_vec.rs`, `bit_set.rs`, `rank_stock.rs`, `segments.rs`, `content_hash.rs`, `order.rs`,
`entropy.rs`, `settings.rs`, `rules.rs`, `codes.rs`.
Settings declarations and the commands `name.*`: `crates/t3dd_engine/src/settings/foundation.rs`
and `crates/t3dd_engine/src/engine_commands/mod.rs`.
