//! The commands of a pair of tracks, in a build of the option `paired-tracks`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9,
//! `docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! `frame.pairing.create` asks the birth of an authority beside the main track, which becomes its
//! mirror; `frame.pairing.destroy` asks its removal; `frame.pairing.status` reads the pairs. The
//! first two deposit their request as `world.track.open` and `world.track.close` do, and answer at
//! once; the events `frame.pairing.created` and `frame.pairing.destroyed` say what came of it.

pub(crate) use set::{CREATE, CREATED, DESTROYED, SET as PAIRING_SET};

#[t3dd_command::command_set]
mod set {
    use super::super::forms::{
        PairCompared, PairDestroyArgs, PairDestroyResult, PairEntry, PairPrintEntry,
        PairStatusArgs, PairStatusResult, TrackOpenResult,
    };
    use super::super::tracks::codes::TRACK_ASKS_FULL;
    use super::super::tracks::{PairAsk, asks_of};
    use t3dd_base::TrackId;
    use t3dd_command::{CommandError, ControlCtx, DestroyCtx, NoArgs, ObserveCtx, Plan, published};
    use t3dd_frame::commands::{PairPrints, PairRecord, StatusReader};
    use t3dd_frame::pairing::codes::{PAIRING_EXISTS, PAIRING_NEEDS_FRESH_TRACK, PAIRING_UNKNOWN};

    /// The name of the command that creates a pair: in the registry, the build has the option.
    pub(crate) const CREATE: &str = FramePairingCreateCommand::NAME;

    /// The pairs of the host, in the order they were formed.
    fn pairs_of(registry: &t3dd_command::Registry) -> Vec<PairRecord> {
        published::<StatusReader>(registry)
            .map(StatusReader::pairs)
            .unwrap_or_default()
    }

    /// The pair `track` is of.
    fn pair_of(registry: &t3dd_command::Registry, track: u16) -> Result<PairRecord, CommandError> {
        pairs_of(registry)
            .into_iter()
            .find(|pair| [pair.authority, pair.mirror].contains(&TrackId::from_raw(track)))
            .ok_or_else(|| {
                CommandError::new(
                    PAIRING_UNKNOWN,
                    t3dd_base::message!("track {track} is of no pair", track = track;
                        hint = "read the pairs"; hint_command = FramePairingStatusCommand::NAME),
                )
            })
    }

    /// `prints` as the status gives them, what the worlds share with `equal` only.
    fn compared(prints: &PairPrints, equal: bool) -> PairCompared {
        let mut compared = PairCompared {
            tick: prints.tick.0,
            names: t3dd_base::saturated_u32(prints.rows.len()),
            ..PairCompared::default()
        };
        for row in &prints.rows {
            let same = row.authority == row.mirror;
            if same && !equal {
                continue;
            }
            let entry = PairPrintEntry {
                name: row.name.to_owned(),
                authority: row.authority.map(|hash| hash.to_string()),
                mirror: row.mirror.map(|hash| hash.to_string()),
            };
            if same {
                compared.equal.push(entry);
            } else {
                compared.parted.push(entry);
            }
        }
        compared
    }

    /// Whether the main track may be paired now: of no pair, paused before its first step. The
    /// conductor judges it again when the authority is born.
    fn may_create(registry: &t3dd_command::Registry) -> Result<(), CommandError> {
        asks_of(registry)?;
        if !pairs_of(registry).is_empty() {
            return Err(CommandError::new(
                PAIRING_EXISTS,
                t3dd_base::message!("the main track is of a pair already";
                    hint = "an authority has one mirror: end the pair first";
                    hint_command = FramePairingDestroyCommand::NAME),
            ));
        }
        let fresh = published::<StatusReader>(registry)
            .is_some_and(|reader| reader.waits_for_its_first_step(TrackId::MAIN));
        if fresh {
            return Ok(());
        }
        Err(CommandError::new(
            PAIRING_NEEDS_FRESH_TRACK,
            t3dd_base::message!("the main track is not fresh: a pair forms before its first step, the track paused";
                hint = "start the program paused, or with the role local_pair"),
        ))
    }

    /// Pair the main track with a second world that holds the truth.
    ///
    /// The main track, which played no step and is paused, becomes the mirror of an authority born
    /// for it: a world of the same seed and the same settings, which makes its resources of the
    /// simulation itself and runs the systems of simulation of the modules. The mirror leads; the
    /// authority plays the same game actions at the same steps. A system of simulation that uses a
    /// resource of the session refuses the pair, and the journal names both. Answers at once with
    /// the number of the birth; `frame.pairing.created` says the pair formed, paused, or the refusal
    /// and its code. Resume it with `frame.resume`.
    #[command(
        name = "frame.pairing.create",
        effect = control,
        phase = immediate,
        scope = global,
        errors(
            t3dd_command::codes::UNAVAILABLE,
            PAIRING_EXISTS,
            PAIRING_NEEDS_FRESH_TRACK,
            TRACK_ASKS_FULL,
        ),
        example(args = "{}"),
    )]
    fn frame_pairing_create(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackOpenResult, CommandError> {
        may_create(ctx.registry())?;
        let ticket = asks_of(ctx.registry())?
            .ask_pair(PairAsk { resume: false })
            .ok_or_else(|| {
                CommandError::new(
                    TRACK_ASKS_FULL,
                    t3dd_base::message!("the births asked and not taken yet fill their queue";
                        hint = "ask again once the births before ended"),
                )
            })?;
        Ok(TrackOpenResult { ticket })
    }

    /// What `frame.pairing.create` would do.
    #[plan]
    fn frame_pairing_create_plan(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        may_create(ctx.registry())?;
        Ok(Plan {
            summary: String::from(
                "a second world is born, paused, and the main track becomes its mirror",
            ),
            ..Plan::default()
        })
    }

    /// End a pair; cannot be undone.
    ///
    /// The world of the authority is removed and the main track plays on alone, an authority again.
    /// Nothing is lost while the two worlds are equal: they hold the same. Parted, what the
    /// authority alone held is lost. Answers at the next boundary, a pause included;
    /// `frame.pairing.destroyed` says the pair ended.
    #[command(
        name = "frame.pairing.destroy",
        effect = destroy,
        no_way_back(reason = "what the world of the authority alone holds, once actions parted it from its mirror"),
        scope = global,
        errors(t3dd_command::codes::UNAVAILABLE, PAIRING_UNKNOWN),
        example(args = "{\"pair\":0}"),
    )]
    fn frame_pairing_destroy(
        args: &PairDestroyArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<PairDestroyResult, CommandError> {
        let registry = ctx.site().registry();
        let pair = pair_of(registry, args.pair)?;
        let asks = asks_of(registry)?;
        Ok(PairDestroyResult {
            authority: pair.authority.to_raw(),
            mirror: pair.mirror.to_raw(),
            asked: asks.board().ask_track_close(pair.authority),
        })
    }

    /// What `frame.pairing.destroy` would do.
    #[plan]
    fn frame_pairing_destroy_plan(
        args: &PairDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let pair = pair_of(ctx.registry(), args.pair)?;
        let lost = if pair.differing == 0 {
            "no action parted the two worlds"
        } else {
            "actions may have parted the two worlds: what the authority alone holds is lost"
        };
        Ok(Plan {
            summary: format!(
                "the world of the track {} would be removed, and the track {} would play alone; {lost}; this cannot be undone",
                pair.authority, pair.mirror
            ),
            ..Plan::default()
        })
    }

    /// Read the pairs of tracks.
    ///
    /// For each: its two tracks, the step each plays next, the steps the mirror leads by and the
    /// most it may, the game actions the authority applied from it, those applied late, and what may
    /// have parted the two worlds. While `frame.pairing.compare` is on, also the last step both began
    /// and the names of what parts them there, each with its two fingerprints.
    #[command(
        name = "frame.pairing.status",
        effect = observe,
        phase = immediate,
        scope = global,
        errors(PAIRING_UNKNOWN),
        example(args = "{}"),
    )]
    fn frame_pairing_status(
        args: &PairStatusArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PairStatusResult, CommandError> {
        let pairs = match args.pair {
            Some(track) => vec![pair_of(ctx.registry(), track)?],
            None => pairs_of(ctx.registry()),
        };
        let reader = published::<StatusReader>(ctx.registry());
        Ok(PairStatusResult {
            pairs: pairs
                .iter()
                .map(|pair| PairEntry {
                    compared: reader
                        .and_then(|reader| reader.pair_prints(pair.authority))
                        .map(|prints| compared(&prints, args.equal)),
                    authority: pair.authority.to_raw(),
                    mirror: pair.mirror.to_raw(),
                    authority_tick: pair.authority_tick.0,
                    mirror_tick: pair.mirror_tick.0,
                    advance: pair.mirror_tick.0.saturating_sub(pair.authority_tick.0),
                    lead: pair.lead,
                    copied: pair.copied,
                    late: pair.late,
                    differing: pair.differing,
                })
                .collect(),
        })
    }

    /// A pair asked by `frame.pairing.create`, or by the role `local_pair`, was formed or refused.
    ///
    /// The number of the birth; the authority born, or `u64::MAX` when it was refused; its mirror;
    /// the head of the hash of the code of the refusal, 0 when formed; then 0.
    #[event_topic(name = "frame.pairing.created")]
    pub type Created;

    /// The end of a pair, asked by `frame.pairing.destroy` or by `world.track.close`.
    ///
    /// The authority; its mirror, which plays alone; the head of the hash of the code of a refusal,
    /// 0 when the pair ended; then 0.
    #[event_topic(name = "frame.pairing.destroyed")]
    pub type Destroyed;
}
