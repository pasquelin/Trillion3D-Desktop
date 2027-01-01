//! The proofs of the expansion, on sets written for the test: what a declaration accepted
//! writes, and each refusal, whose text names the command and the rule. A refusal of the
//! expansion is an error the compiler shows at its place; a refusal at compile time is a check
//! written in the code, whose text names the command. (The place of an error is not readable
//! here: outside a compiler, the spans of `proc-macro2` carry no position.)

use proc_macro2::TokenStream;
use quote::quote;

use super::{MACRO_SUPPORT, command_set, marker_name, reflect_crate, topic_static};
use crate::types::{Role, command_type};
use t3dd_macro_support::test_support::{compact, holds};

/// The code `#[command_set(arguments)]` writes for `item`, as text; a failure when it is
/// refused.
fn written(arguments: TokenStream, item: TokenStream) -> Result<String, String> {
    let code = command_set(arguments, item).map_err(|error| format!("refused: {error}"))?;
    // Valid Rust, whole, and no refusal in it.
    let (refusals, _) = refusals_of(code.clone())?;
    if !refusals.is_empty() {
        return Err(format!("refused: {refusals:?}"));
    }
    Ok(code.to_string())
}

/// The refusals a set writes, each the text of a `compile_error!`, and the rest of its code.
fn refusals_of(code: TokenStream) -> Result<(Vec<String>, String), String> {
    let file =
        syn::parse2::<syn::File>(code.clone()).map_err(|error| format!("{error}: {code}"))?;
    let mut refusals = Vec::new();
    let mut rest = TokenStream::new();
    for item in file.items {
        match &item {
            syn::Item::Macro(call)
                if call
                    .mac
                    .path
                    .segments
                    .last()
                    .is_some_and(|last| last.ident == "compile_error") =>
            {
                let text: syn::LitStr = call.mac.parse_body().map_err(|error| error.to_string())?;
                refusals.push(text.value());
            }
            _ => rest.extend(quote!(#item)),
        }
    }
    Ok((refusals, rest.to_string()))
}

/// The text of the refusals of `item`; a failure when the set accepts it.
fn refused(arguments: TokenStream, item: TokenStream) -> Result<String, String> {
    match command_set(arguments, item) {
        Ok(code) => {
            let (refusals, rest) = refusals_of(code)?;
            if refusals.is_empty() {
                Err(format!("accepted: {rest}"))
            } else {
                Ok(refusals.join("\n"))
            }
        }
        Err(error) => Ok(error
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
            .join("\n")),
    }
}

/// Whether `text` does not hold `part`, spaces aside.
fn lacks(text: &str, part: &str) -> Result<(), String> {
    if compact(text).contains(&compact(part)) {
        Err(format!("`{part}` is in: {text}"))
    } else {
        Ok(())
    }
}

/// A set of one command of the module `demo`: its attribute and its function given.
fn one_command(attribute: TokenStream, function: TokenStream) -> TokenStream {
    quote! {
        mod commands {
            #[command(#attribute)]
            #function

            /// What `step` would change.
            #[plan]
            fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                Ok(Plan::default())
            }
        }
    }
}

/// The handler of a control, documented.
fn control_step() -> TokenStream {
    quote! {
        /// Advance the simulation by `steps` fixed steps, then stay paused.
        ///
        /// Answers the step reached.
        fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
            Ok(StepDone::default())
        }
    }
}

/// The handler of a game action, documented.
fn walk() -> TokenStream {
    quote! {
        /// Walk the player of the stamp.
        fn step(args: StepArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
            Ok(NoResult::default())
        }
    }
}

fn module() -> TokenStream {
    quote!(module = "demo")
}

#[test]
fn accepted_set_writes_its_parts() -> Result<(), String> {
    let code = written(
        module(),
        quote! {
            mod commands {
                use super::*;

                /// Advance the simulation by `steps` fixed steps, then stay paused.
                ///
                /// Answers the step reached;
                /// one step at least.
                #[command(name = "demo.sim.step", effect = control, errors(codes::NOT_PAUSED),
                          example(args = r#"{"steps": 1}"#, result = r#"{"tick": 1}"#),
                          requires(gpu, document_open), when_module_off = allow, admin,
                          idempotent, alloc_free, since = 2,
                          deprecated(replaced_by = "demo.sim.advance_run", until = "P3"),
                          available = super::when_paused, title = "demo.step_title")]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What `demo.sim.step` would change.
                #[plan]
                fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }

                /// The simulation stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SimStepped = StepDone;
            }
        },
    )?;
    for part in [
        "const DECL : & 'static :: t3dd_command :: CommandDecl = { static __T3DD_DECL : :: t3dd_command :: CommandDecl = :: t3dd_command :: CommandDecl {",
        "title : \"demo.step_title\"",
        "details : \"Answers the step reached;\\none step at least.\"",
        "examples : & [:: t3dd_command :: Example { args : r#\"{\"steps\": 1}\"# , result : :: core :: option :: Option :: Some (r#\"{\"tick\": 1}\"#) }]",
        "errors : & [& codes :: NOT_PAUSED]",
        "requires : :: t3dd_command :: Capabilities :: NONE . with (:: t3dd_command :: Capabilities :: GPU) . with (:: t3dd_command :: Capabilities :: DOCUMENT_OPEN)",
        "when_module_off : :: t3dd_command :: WhenModuleOff :: Allow",
        "admin : true",
        "idempotent : true",
        "alloc_free : true",
        "since : 2u32",
        "deprecated : :: core :: option :: Option :: Some (:: t3dd_command :: Deprecation { replaced_by : \"demo.sim.advance_run\" , until : \"P3\" })",
        "plan : :: core :: option :: Option :: Some (__t3dd_plan_step)",
        "available : :: core :: option :: Option :: Some (super :: when_paused) ,\
         .. :: t3dd_command :: CommandDecl :: new (\"demo.sim.step\" , \
         \"Advance the simulation by `steps` fixed steps, then stay paused.\" , \
         < StepArgs as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , \
         < StepDone as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , \
         :: t3dd_command :: Entry :: Control (__t3dd_run_step) ,) }",
        "enum StepCommand { }",
        "impl :: t3dd_command :: TypedCommand for StepCommand { type Args = StepArgs ; type Result = StepDone ;",
        // The static in a scope of its own: its address the identity, no name to meet.
        ":: t3dd_command :: Entry :: Control (__t3dd_run_step) ,) } ; & __T3DD_DECL } ; }",
        "pub const NAME : & 'static str = \"demo.sim.step\" ;",
        "pub const REF : :: t3dd_command :: CommandRef = :: t3dd_command :: CommandRef :: new (Self :: NAME)",
        "impl :: t3dd_command :: SystemSendable for StepCommand { }",
        "* out = step (args , ctx) ? ; :: core :: result :: Result :: Ok (:: t3dd_command :: Applied :: Done)",
        "fn __t3dd_plan_step (args : & dyn :: t3dd_command :: __macro_support :: Reflect , ctx : & mut :: t3dd_command :: ObserveCtx < '_ > ,)",
        "pub static SIM_STEPPED : :: t3dd_command :: TopicDecl = :: t3dd_command :: TopicDecl { name : \"demo.sim.stepped\" , summary : \"The simulation stepped.\" , payload : < SimStepped as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , }",
        "pub static SET : :: t3dd_command :: CommandSet = :: t3dd_command :: CommandSet { module : :: core :: option :: Option :: Some (:: t3dd_command :: __macro_support :: ModuleName (\"demo\")) , commands : & [< StepCommand as :: t3dd_command :: TypedCommand > :: DECL] , topics : & [& SIM_STEPPED] , }",
        "fn __t3dd_types_mismatch () -> :: t3dd_command :: CommandError",
    ] {
        holds(&code, part)?;
    }
    // The typed functions are kept as written, their marks taken off.
    holds(
        &code,
        "fn step (args : & StepArgs , ctx : & mut ControlCtx < '_ >)",
    )?;
    lacks(&code, "# [command")?;
    lacks(&code, "# [plan]")?;
    lacks(&code, "# [event_topic")?;
    // Not a game action, nor a gesture.
    lacks(&code, "PlayInput for")?;
    lacks(&code, "takes_path")?;
    lacks(&code, "is_gesture_phase")?;
    // A key not given keeps the default of `CommandDecl::new`, written there only.
    for key in [
        "phase :",
        "scope :",
        "undo :",
        "destructive :",
        "play :",
        "play_rate :",
        "gesture :",
        "priority :",
        "resumable :",
        "deprecated : :: core :: option :: Option :: None",
        "apply :",
        "gate_check :",
    ] {
        lacks(&code, key)?;
    }
    Ok(())
}

#[test]
fn a_module_declared_elsewhere_is_named_by_its_path() -> Result<(), String> {
    let code = written(
        quote!(module = crate::MODULE_NAME),
        quote! {
            mod commands {
                /// The demo stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SimStepped = NoResult;
            }
        },
    )?;
    // The constant itself, never a copy of its text; checked as a name written in the set.
    holds(
        &code,
        "module : :: core :: option :: Option :: Some (crate :: MODULE_NAME) ,",
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_name_segment ((crate :: MODULE_NAME) . 0)",
    )?;
    holds(
        &code,
        "The commands and topics of the module that `crate::MODULE_NAME` names: what",
    )?;
    Ok(())
}

#[test]
fn a_topic_declared_elsewhere_is_named_by_its_path() -> Result<(), String> {
    let code = written(
        quote!(module = "demo"),
        quote! {
            mod commands {
                /// The demo stepped.
                #[event_topic(name = crate::STEPPED_TOPIC)]
                pub type SimStepped = NoResult;
            }
        },
    )?;
    // The constant itself, never a copy of its text; checked by the rule of the registry.
    holds(&code, "name : crate :: STEPPED_TOPIC ,")?;
    holds(
        &code,
        ":: t3dd_command :: grammar :: check_topic_name (crate :: STEPPED_TOPIC) . is_ok ()",
    )?;
    holds(
        &code,
        "The topic that `crate::STEPPED_TOPIC` names: The demo stepped.",
    )?;
    Ok(())
}

#[test]
fn a_topic_named_by_a_path_is_compared_to_the_others_at_compile_time() -> Result<(), String> {
    let code = written(
        quote!(module = "demo"),
        quote! {
            mod commands {
                /// The demo started.
                #[event_topic(name = "demo.started")]
                pub type SimStarted = NoResult;

                /// The demo stepped.
                #[event_topic(name = crate::STEPPED_TOPIC)]
                pub type SimStepped = NoResult;
            }
        },
    )?;
    holds(
        &code,
        ":: t3dd_command :: grammar :: same_text (crate :: STEPPED_TOPIC . as_bytes () , \"demo.started\" . as_bytes ())",
    )?;
    holds(
        &code,
        "the topics `demo.started` and `crate::STEPPED_TOPIC` have the same name",
    )?;
    Ok(())
}

#[test]
fn a_topic_name_neither_text_nor_path_is_refused_by_its_form() -> Result<(), String> {
    let text = refused(
        quote!(module = "demo"),
        quote! {
            mod commands {
                /// The demo stepped.
                #[event_topic(name = 3)]
                pub type SimStepped = NoResult;
            }
        },
    )?;
    holds(&text, "or `name = <path of the constant of its name>`")?;
    Ok(())
}

#[test]
fn a_module_neither_text_nor_path_is_refused_by_its_form() -> Result<(), String> {
    let text = refused(
        quote!(module = 3),
        quote! {
            mod commands {}
        },
    )?;
    holds(
        &text,
        "`module` takes the name of the module or the path of its constant",
    )?;
    Ok(())
}

#[test]
fn foundation_set_has_no_module() -> Result<(), String> {
    let code = written(
        TokenStream::new(),
        quote! {
            mod commands {
                /// The foundation changed.
                #[event_topic(name = "command.catalog_changed")]
                pub type CatalogChanged = NoResult;
            }
        },
    )?;
    holds(
        &code,
        "module : :: core :: option :: Option :: None , commands : & [] , topics : & [& CATALOG_CHANGED]",
    )?;
    // Without a command, no helper answers a value of another type, and no verb is checked.
    lacks(&code, "__t3dd_types_mismatch")?;
    lacks(&code, "is_verb")?;
    Ok(())
}

#[test]
fn a_topic_without_a_type_carries_the_words_of_an_event() -> Result<(), String> {
    let code = written(
        TokenStream::new(),
        quote! {
            mod commands {
                /// A job moved forward.
                #[event_topic(name = "job.progress")]
                pub(crate) type JobProgress;

                /// Not a topic: left to the compiler, which refuses it.
                type Plain;
            }
        },
    )?;
    holds(&code, "type Plain ;")?;
    lacks(&code, "type Plain =")?;
    holds(
        &code,
        "# [doc = r\" A job moved forward.\"] pub (crate) type JobProgress = :: t3dd_command :: EventWords ;",
    )?;
    holds(
        &code,
        "pub (crate) static JOB_PROGRESS : :: t3dd_command :: TopicDecl = :: t3dd_command :: TopicDecl { name : \"job.progress\" , summary : \"A job moved forward.\" , payload : < JobProgress as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , }",
    )?;
    Ok(())
}

#[test]
fn a_topic_without_a_type_the_set_cannot_read_is_refused() -> Result<(), String> {
    let topic = "`#[event_topic]` marks a type alias of the payload of the topic: \
                 `pub type JobProgress;` for the words of an event, \
                 `pub type JobProgress = ProgressPayload;` for another type; an alias written \
                 without its type has no parameter, no bound and no `where`";
    let posed = "a mark of the set (`#[command]`, `#[plan]`, `#[event_topic]`) is not posed by \
                 `#[cfg_attr(…)]`";
    let cases = [
        (
            quote! {
                #[event_topic(name = "job.progress")]
                pub type JobProgress<T>;
            },
            topic,
        ),
        (
            quote! {
                #[event_topic(name = "job.progress")]
                pub type JobProgress: Clone;
            },
            topic,
        ),
        (
            quote! {
                #[event_topic(name = "job.progress")]
                pub type JobProgress where Self: Sized;
            },
            topic,
        ),
        (
            quote! {
                #[cfg_attr(feature = "demo", event_topic(name = "job.progress"))]
                pub type JobProgress;
            },
            posed,
        ),
    ];
    for (items, text) in cases {
        let refusals = refused(TokenStream::new(), quote!(mod commands { #items }))?;
        holds(&refusals, text)?;
        // Refused, the alias stays without its mark: nothing else fails with it.
        let code = command_set(TokenStream::new(), quote!(mod commands { #items }))
            .map_err(|error| error.to_string())?;
        lacks(&refusals_of(code)?.1, "# [event_topic")?;
    }
    Ok(())
}

#[test]
fn a_family_of_codes_is_written_as_its_path() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                errors = codes::SIM,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    // The constant itself, shared by the commands that name it: never its codes one by one.
    holds(&code, "errors : codes :: SIM ,")?;
    lacks(&code, "errors : & [")
}

#[test]
fn names_follow_grammar() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    // Against the bounds and the segments of the grammar, never a copy of them.
    holds(
        &code,
        "13usize <= :: t3dd_command :: __macro_support :: NAME_MAX_BYTES",
    )?;
    holds(
        &code,
        "3usize <= :: t3dd_command :: __macro_support :: NAME_MAX_SEGMENTS",
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_name_segment (\"demo\") && :: t3dd_command :: __macro_support :: \
         is_name_segment (\"sim\") && :: t3dd_command :: __macro_support :: \
         is_name_segment (\"step\")",
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_verb_segment (\"step\")",
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: NAME_MIN_SEGMENTS <= 3usize",
    )?;
    holds(
        &code,
        "the last segment `step` of the command `demo.sim.step` is no verb of \
         `t3dd_command::grammar::VERBS`, alone or as `verb_object`",
    )?;
    holds(
        &code,
        "the name of the command `demo.sim.step` is outside the grammar of names: segments \
         `[a-z][a-z0-9_]*` joined by dots",
    )?;
    holds(
        &code,
        "is longer than `t3dd_command::grammar::NAME_MAX_BYTES`",
    )?;
    holds(
        &code,
        "has more segments than `t3dd_command::grammar::NAME_MAX_SEGMENTS`",
    )?;
    // A module is one segment, checked whole: a dot in it is refused.
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_name_segment (\"demo\") , \"{}\" , \"the module `demo`",
    )?;
    // The summary, against its bound.
    holds(
        &code,
        "64usize <= :: t3dd_command :: __macro_support :: SUMMARY_MAX_CHARS",
    )?;
    // A name of one segment is refused against the least of the grammar, never a copy of it.
    let code = written(
        module(),
        one_command(
            quote!(name = "step", effect = control, example(args = "{}")),
            control_step(),
        ),
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: NAME_MIN_SEGMENTS <= 1usize",
    )?;
    holds(
        &code,
        "the name of the command `step` has fewer segments than \
         `t3dd_command::grammar::NAME_MIN_SEGMENTS`: a domain, then its verb",
    )?;
    // A topic: the same grammar, without a verb.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// The simulation stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SimStepped = StepDone;
            }
        },
    )?;
    holds(&code, "is_name_segment (\"stepped\")")?;
    lacks(&code, "is_verb")?;
    // Its summary, against the bound of a command's.
    holds(
        &code,
        "23usize <= :: t3dd_command :: __macro_support :: SUMMARY_MAX_CHARS",
    )?;
    holds(
        &code,
        "the summary of the topic `demo.sim.stepped` is longer than \
         `t3dd_command::grammar::SUMMARY_MAX_CHARS`",
    )?;
    let code = written(
        module(),
        quote! {
            mod commands {
                /// The simulation stepped.
                #[event_topic(name = "stepped")]
                pub type SimStepped = StepDone;
            }
        },
    )?;
    holds(
        &code,
        "the name of the topic `stepped` has fewer segments than \
         `t3dd_command::grammar::NAME_MIN_SEGMENTS`: a domain, then its event",
    )?;
    // The replacement of a former name follows the grammar of a command.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}"),
                deprecated(replaced_by = "Demo.sim.jump", until = "P3")
            ),
            control_step(),
        ),
    )?;
    holds(
        &code,
        "the name of the replacement of `demo.sim.step`, `Demo.sim.jump` is outside the grammar \
         of names",
    )?;
    holds(
        &code,
        "the last segment `jump` of the replacement of `demo.sim.step`, `Demo.sim.jump` is no \
         verb",
    )?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_verb_segment (\"jump\")",
    )?;
    Ok(())
}

#[test]
fn play_inputs_follow_their_rules() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(name = "demo.walk.run", play = input, rate = 30 per second, alloc_free, example(args = "{}")),
            walk(),
        ),
    )?;
    for part in [
        ":: t3dd_command :: Entry :: Play (__t3dd_run_step)",
        "play : :: t3dd_command :: PlayKind :: Input",
        "play_rate : 30u32",
        "alloc_free : true",
        "impl :: t3dd_command :: PlayInput for StepCommand { }",
        "impl :: t3dd_command :: SystemSendable for StepCommand { }",
        "ctx : & mut :: t3dd_command :: PlayCtx < '_ >",
        // By value: copied out of the value the reader filled.
        "* out = step (__t3dd_copied (args) , ctx) ?",
        "trait __T3ddCopiedArguments : :: core :: marker :: Copy { }",
        "impl < T : :: core :: marker :: Copy > __T3ddCopiedArguments for T { }",
        "const fn __t3dd_copied < T : __T3ddCopiedArguments > (value : & T) -> T { * value }",
        "the arguments `{Self}` of the game action `demo.walk.run` are not `Copy` (DEC-136",
        ":: core :: mem :: size_of :: < StepArgs > () <= :: t3dd_command :: PLAY_ARGS_MAX_BYTES",
        "the arguments of the game action `demo.walk.run` are larger than \
         `t3dd_command::PLAY_ARGS_MAX_BYTES`",
    ] {
        holds(&code, part)?;
    }
    for (attribute, rule) in [
        (
            quote!(effect = edit),
            "the game action `demo.walk.run` is of class `control`, not `edit`",
        ),
        (
            quote!(scope = global),
            "the game action `demo.walk.run` is of scope `track`",
        ),
        (
            quote!(phase = immediate),
            "the game action `demo.walk.run` is applied at the boundary of its step, \
             `frame_boundary`",
        ),
        (
            quote!(undo = step),
            "the game action `demo.walk.run` is `undo = none`",
        ),
        (
            quote!(gesture = "drag"),
            "the game action `demo.walk.run` takes no `gesture`",
        ),
        (
            quote!(checked_by = check),
            "the game action `demo.walk.run` takes no `checked_by`",
        ),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(name = "demo.walk.run", play = input, alloc_free, example(args = "{}"), #attribute),
                walk(),
            ),
        )?;
        holds(&text, rule)?;
        holds(&text, "(DEC-136")?;
    }
    // Allocation-free is written, never assumed.
    let text = refused(
        module(),
        one_command(
            quote!(name = "demo.walk.run", play = input, example(args = "{}")),
            walk(),
        ),
    )?;
    holds(
        &text,
        "the game action `demo.walk.run` allocates nothing on the frame: write `alloc_free`",
    )?;
    // Its context is the world of its track and its stamp.
    let text = refused(
        module(),
        one_command(
            quote!(
                name = "demo.walk.run",
                play = input,
                alloc_free,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(
        &text,
        "the command `demo.walk.run` receives `&mut PlayCtx<'_>`",
    )?;
    // A quota of zero is the quota of the settings: say nothing.
    let text = refused(
        module(),
        one_command(
            quote!(name = "demo.walk.run", play = input, rate = 0 per second, alloc_free, example(args = "{}")),
            walk(),
        ),
    )?;
    holds(&text, "without `rate`, the quota of the settings holds")?;
    let text = refused(
        module(),
        one_command(
            quote!(
                name = "demo.walk.run",
                play = input,
                rate = 30,
                alloc_free,
                example(args = "{}")
            ),
            walk(),
        ),
    )?;
    holds(
        &text,
        "a quota is written with its unit: `rate = <n> per second`",
    )?;
    let text = refused(
        module(),
        one_command(
            quote!(name = "demo.walk.run", play = input, rate = 30 per minute, alloc_free, example(args = "{}")),
            walk(),
        ),
    )?;
    holds(
        &text,
        "a quota is written with its unit: `rate = <n> per second`",
    )?;
    // Taken by reference, its arguments are checked `Copy` by a function only `Copy` passes.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.walk.run",
                play = input,
                alloc_free,
                example(args = "{}")
            ),
            quote! {
                /// Walk the player of the stamp.
                fn step(args: &StepArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
                    Ok(NoResult::default())
                }
            },
        ),
    )?;
    holds(&code, "* out = step (args , ctx) ?")?;
    holds(&code, "__t3dd_copied :: < StepArgs >")?;
    holds(
        &code,
        "trait __T3ddCopiedArguments : :: core :: marker :: Copy { }",
    )?;
    holds(
        &code,
        "the arguments `{Self}` of the game action `demo.walk.run` are not `Copy` (DEC-136",
    )?;
    Ok(())
}

#[test]
fn play_input_refuses_path_argument() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.walk.run",
                play = input,
                alloc_free,
                example(args = "{}")
            ),
            walk(),
        ),
    )?;
    holds(
        &code,
        "! :: t3dd_command :: __macro_support :: takes_path_at_first_level (< StepArgs as :: \
         t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC)",
    )?;
    holds(
        &code,
        "the game action `demo.walk.run` takes a path (command.path_in_play_input): a sound \
         plays by a named event",
    )?;
    // A command that is not a game action does not look for one.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    lacks(&code, "takes_path")?;
    lacks(&code, "PLAY_ARGS_MAX_BYTES")?;
    Ok(())
}

#[test]
fn plan_pairs_with_its_command_by_name() -> Result<(), String> {
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the command `demo.sim.step` of class `control` has no plan for its dry run: write \
         `#[plan] fn step_plan(args: &Args, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError>`",
    )?;
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// What nothing would change.
                #[plan]
                fn stop_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the plan `stop_plan` names no command of the set: the plan of the command `stop` is the \
         function `stop_plan`",
    )?;
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan(step)]
                fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(&text, "`#[plan]` takes nothing")?;
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan]
                fn step_plan(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the plan `step_plan` describes without applying: its context is `&ObserveCtx<'_>`",
    )?;
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan]
                fn step_plan(args: &StepArgs) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the plan `step_plan` takes the arguments of its command and a context of observation",
    )?;
    // A plan that takes its arguments by value: copied, by a function only `Copy` passes.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan]
                fn step_plan(args: StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(&code, "step_plan (__t3dd_copied (args) , ctx)")?;
    holds(
        &code,
        "the plan `step_plan` takes its arguments `{Self}` by value, which are not `Copy`",
    )?;
    // An observation may have a plan: its dry run then says what it would read.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would read.
                #[plan]
                fn get_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(
        &code,
        "plan : :: core :: option :: Option :: Some (__t3dd_plan_get)",
    )?;
    // An observation needs none: its dry run then says what it found.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, phase = immediate, example(args = "{}"))]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    lacks(&code, "plan :")?;
    holds(
        &code,
        ":: t3dd_command :: Entry :: Observe (__t3dd_run_get)",
    )?;
    holds(&code, "phase : :: t3dd_command :: Phase :: Immediate")?;
    Ok(())
}

#[test]
fn context_follows_the_class() -> Result<(), String> {
    for (effect, context) in [
        (quote!(observe), "&ObserveCtx<'_>"),
        (quote!(edit), "&mut EditCtx<'_>"),
        (quote!(persist), "&mut PersistCtx<'_>"),
        (quote!(destroy), "&mut DestroyCtx<'_>"),
        (quote!(external), "&mut ExternalCtx<'_>"),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(name = "demo.sim.step", effect = #effect, example(args = "{}")),
                control_step(),
            ),
        )?;
        holds(
            &text,
            &format!(
                "the command `demo.sim.step` receives `{context}`: its context is what its class lets it touch"
            ),
        )?;
    }
    // An edit says besides whether it may go on at the next boundary.
    for (effect, variant, said) in [
        (
            quote!(edit),
            "Edit",
            quote!(takes_several_boundaries = false,),
        ),
        (quote!(persist), "Persist", TokenStream::new()),
        (quote!(destroy), "Destroy", quote!(undone_by = result,)),
        (quote!(external), "External", TokenStream::new()),
    ] {
        let context = syn::Ident::new(&format!("{variant}Ctx"), proc_macro2::Span::call_site());
        let code = written(
            module(),
            one_command(
                quote!(name = "demo.sim.step", effect = #effect, #said example(args = "{}")),
                quote! {
                    /// Advance.
                    fn step(args: &StepArgs, ctx: &mut #context<'_>) -> Result<StepDone, CommandError> {
                        Ok(StepDone::default())
                    }
                },
            ),
        )?;
        holds(
            &code,
            &format!(":: t3dd_command :: Entry :: {variant} (__t3dd_run_step)"),
        )?;
        holds(
            &code,
            &format!("ctx : & mut :: t3dd_command :: {variant}Ctx < '_ >"),
        )?;
    }
    Ok(())
}

#[test]
fn background_job_runs_step_by_step() -> Result<(), String> {
    let job = quote! {
        /// Bake, step by step.
        fn step(args: &StepArgs, result: &mut StepDone, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError> {
            Ok(JobStep::Done)
        }
    };
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.bake.run",
                effect = edit,
                phase = background,
                priority = background,
                resumable = checkpoint,
                applied_at_boundary = apply_bake,
                example(args = "{}")
            ),
            job.clone(),
        ),
    )?;
    for part in [
        ":: t3dd_command :: Entry :: Background { effect : :: t3dd_command :: Effect :: Edit , run : __t3dd_run_step }",
        "phase : :: t3dd_command :: Phase :: Background",
        "priority : :: t3dd_command :: JobPriority :: Background",
        "resumable : :: t3dd_command :: Resumable :: Checkpoint",
        "apply : :: core :: option :: Option :: Some (__t3dd_apply_step)",
        ") -> :: core :: result :: Result < :: t3dd_command :: JobStep , :: t3dd_command :: CommandError >",
        "ctx : & mut :: t3dd_command :: JobCtx < '_ >",
        "step (args , out , ctx)",
        "apply_bake (args , out , ctx)",
        "ctx : & mut :: t3dd_command :: EditCtx < '_ >",
    ] {
        holds(&code, part)?;
    }
    let text = refused(
        module(),
        one_command(
            quote!(
                name = "demo.bake.run",
                effect = edit,
                phase = background,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&text, "the job `demo.bake.run` runs step by step")?;
    holds(
        &text,
        "the command `demo.bake.run` receives `&mut JobCtx<'_>`",
    )?;
    // Its end is applied to a document by a job that changes one, never by another class.
    for effect in [quote!(edit), quote!(persist), quote!(destroy)] {
        written(
            module(),
            one_command(
                quote!(
                    name = "demo.bake.run",
                    effect = #effect,
                    phase = background,
                    way_back = step,
                    applied_at_boundary = apply_bake,
                    example(args = "{}")
                ),
                job.clone(),
            ),
        )?;
    }
    for (effect, word) in [
        (quote!(observe), "observe"),
        (quote!(control), "control"),
        (quote!(external), "external"),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(
                    name = "demo.bake.run",
                    effect = #effect,
                    phase = background,
                    applied_at_boundary = apply_bake,
                    example(args = "{}")
                ),
                job.clone(),
            ),
        )?;
        holds(
            &text,
            &format!(
                "`applied_at_boundary` applies what the job `demo.bake.run` made to a document at \
                 the boundary of its track: a job of class `edit`, `persist` or `destroy`, not \
                 `{word}`"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn keys_stand_in_their_place() -> Result<(), String> {
    for (attribute, rule) in [
        (
            quote!(gesture = "drag"),
            "the command `demo.sim.step` declares a gesture but is not an edit",
        ),
        (
            quote!(destructive),
            "the destructive command `demo.sim.step` says neither its way back nor that it has none",
        ),
        (
            quote!(way_back = copy),
            "`way_back` takes `step`, a step of undo",
        ),
        (
            quote!(undone_by(command = "demo.sim.run")),
            "`undone_by` takes the name of the command that puts back what was taken away",
        ),
        (
            quote!(no_way_back(loses_work)),
            "`no_way_back` takes `reason = \"…\"`, what is lost in words",
        ),
        (
            quote!(way_back = step, no_way_back(reason = "gone")),
            "a command says one way back",
        ),
        (
            quote!(connection_state),
            "`connection_state` says that an `observe` command opens or ends a state of its own \
             connection; the command `demo.sim.step` is `control`",
        ),
        (
            quote!(takes_several_boundaries = true),
            "`takes_several_boundaries` says that an edit may go on at the next boundary, refused \
             as a step of a batch; the command `demo.sim.step` is `control`",
        ),
        (
            quote!(rate = 3 per second),
            "`rate` is the quota of a game action: the command `demo.sim.step` is not `play = input`",
        ),
        (
            quote!(priority = interactive),
            "`priority` belongs to a background job",
        ),
        (
            quote!(resumable = in_process),
            "`resumable` belongs to a background job",
        ),
        (
            quote!(applied_at_boundary = apply),
            "`applied_at_boundary` belongs to a background job",
        ),
        (quote!(effect = control), "this key is given twice"),
        (
            quote!(admin = true),
            "`admin` takes no value: write `admin` alone",
        ),
        (
            quote!(colour = "red"),
            "a command takes `name`, `title`, `effect`",
        ),
        (
            quote!(phase = later),
            "`later` is not a phase: `immediate`, `frame_boundary` or `background`",
        ),
        (
            quote!(errors = "demo.not_paused"),
            "a family of codes is the path of a constant `&[&ErrorCode]`: `errors = FAMILY`",
        ),
        (
            quote!(errors(codes::NOT_PAUSED), errors = codes::SIM),
            "this key is given twice",
        ),
        (
            quote!(errors("demo.not_paused")),
            "a code is the path of its static",
        ),
        (
            quote!(example(result = "{}")),
            "an example gives the arguments of the call",
        ),
        (
            quote!(deprecated(replaced_by = "demo.sim.advance_run")),
            "a former name says its replacement",
        ),
        (quote!(since = 0), "a level of API, one at least"),
        (
            quote!(requires(gpu = true)),
            "a capability is one word, without a value",
        ),
        (
            quote!(requires(host::gpu)),
            "a capability is one word: `gpu`, `window`, `editor`, `document_open`",
        ),
        (
            quote!(example(args = "{}", output = "{}")),
            "an example takes `args` and, when it is deterministic, `result`",
        ),
        (
            quote!(deprecated(
                replaced_by = "demo.sim.run",
                until = "P3",
                since = "P1"
            )),
            "a former name takes `replaced_by` and `until`",
        ),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(name = "demo.sim.step", effect = control, example(args = "{}"), #attribute),
                control_step(),
            ),
        )?;
        holds(&text, rule)?;
    }
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Rename at once.
                #[command(name = "demo.name.set", effect = edit, phase = immediate, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut EditCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan]
                fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the edit `demo.name.set` is `immediate`: an edit is applied at the boundary of its track",
    )?;
    Ok(())
}

/// A destructive command says its way back, written in its declaration with the mark `destructive`;
/// one that says none, or an observation that says one, is refused. Faults caught: the way back read
/// but not written; the mark left out of a command that only says its way back; a condition lost; a
/// `destroy` let through without a word.
#[test]
fn a_destructive_command_says_its_way_back() -> Result<(), String> {
    for (key, field) in [
        (
            quote!(undone_by = "demo.sim.run"),
            "Command { command : \"demo.sim.run\" , when : :: core :: option :: Option :: None }",
        ),
        (
            quote!(undone_by(command = "demo.sim.run", while = "paused")),
            "Command { command : \"demo.sim.run\" , when : :: core :: option :: Option :: Some (\"paused\") }",
        ),
        (
            quote!(undone_by = RunCommand::NAME),
            "Command { command : RunCommand :: NAME , when : :: core :: option :: Option :: None }",
        ),
        (quote!(undone_by = result), "InResult"),
        (
            quote!(no_way_back(reason = "the game under way")),
            "Never { reason : \"the game under way\" , loses_work : false }",
        ),
        (
            quote!(destructive, no_way_back(reason = "the work", loses_work)),
            "Never { reason : \"the work\" , loses_work : true }",
        ),
    ] {
        let code = written(
            module(),
            one_command(
                quote!(name = "demo.sim.step", effect = control, example(args = "{}"), #key),
                control_step(),
            ),
        )?;
        holds(
            &code,
            &format!(
                "way_back : :: core :: option :: Option :: Some (:: t3dd_command :: WayBack :: {field})"
            ),
        )?;
        holds(&code, "destructive : true")?;
    }
    for (effect, context, key, rule) in [
        (
            quote!(destroy),
            quote!(DestroyCtx),
            TokenStream::new(),
            "the destructive command `demo.sim.step` says neither its way back",
        ),
        (
            quote!(observe),
            quote!(ObserveCtx),
            quote!(undone_by = result,),
            "the command `demo.sim.step` is `observe`, which changes nothing",
        ),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(name = "demo.sim.step", effect = #effect, #key example(args = "{}")),
                quote! {
                    /// Advance.
                    fn step(args: &StepArgs, ctx: &mut #context<'_>) -> Result<StepDone, CommandError> {
                        Ok(StepDone::default())
                    }
                },
            ),
        )?;
        holds(&text, rule)?;
    }
    Ok(())
}

/// An edit says whether it may take several boundaries, and the declaration says it, `true` or
/// `false`; unsaid, the edit is refused, the saying has no default; a value of another form is
/// refused; a background job of class `edit` is refused the key. Faults caught: the key read but
/// not written into the declaration; an edit let through without saying, at a default; the key
/// let through on a job, refused only at its registration.
#[test]
fn long_edit_says_it_takes_several_boundaries() -> Result<(), String> {
    let edit = |key: TokenStream| {
        one_command(
            quote!(name = "demo.many.set", effect = edit, undo = step, example(args = "{}") #key),
            quote! {
                /// Edit many.
                fn step(args: &StepArgs, ctx: &mut EditCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        )
    };
    for said in [true, false] {
        let code = written(module(), edit(quote!(, takes_several_boundaries = #said)))?;
        holds(
            &code,
            &format!("takes_several_boundaries : :: core :: option :: Option :: Some ({said})"),
        )?;
    }
    let unsaid = refused(module(), edit(TokenStream::new()))?;
    holds(
        &unsaid,
        "the edit `demo.many.set` does not say whether it may go on at the next boundary: write \
         `takes_several_boundaries = true` when it reads `EditCtx::past_deadline` or calls \
         `EditCtx::again` (or cannot know), `takes_several_boundaries = false` otherwise",
    )?;
    for form in [
        quote!(, takes_several_boundaries),
        quote!(, takes_several_boundaries = "yes"),
    ] {
        let text = refused(module(), edit(form))?;
        holds(
            &text,
            "an edit says `takes_several_boundaries = true` when it may go on at the next boundary",
        )?;
    }
    // A background job of class `edit` is no edit of the boundary: the key is refused there too.
    let job = refused(
        module(),
        one_command(
            quote!(
                name = "demo.bake.run",
                effect = edit,
                phase = background,
                takes_several_boundaries = false,
                example(args = "{}")
            ),
            quote! {
                /// Bake, step by step.
                fn step(args: &StepArgs, result: &mut StepDone, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError> {
                    Ok(JobStep::Done)
                }
            },
        ),
    )?;
    holds(
        &job,
        "`takes_several_boundaries` says that an edit may go on at the next boundary, refused as \
         a step of a batch; the command `demo.bake.run` is a background job",
    )?;
    Ok(())
}

#[test]
fn gesture_command_names_its_phase() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.drag.run",
                effect = edit,
                undo = step,
                gesture = "drag",
                takes_several_boundaries = false,
                example(args = "{}")
            ),
            quote! {
                /// Drag.
                fn step(args: &StepArgs, ctx: &mut EditCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    for part in [
        "gesture : :: core :: option :: Option :: Some (\"drag\")",
        "undo : :: t3dd_command :: UndoKind :: Step",
        ":: t3dd_command :: __macro_support :: is_name_segment (\"drag\")",
        ":: t3dd_command :: __macro_support :: has_field (< StepArgs as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , :: t3dd_command :: __macro_support :: GESTURE_PHASE_FIELD)",
        "the gesture command `demo.drag.run` takes the argument \
         `t3dd_command::grammar::GESTURE_PHASE_FIELD`, `phase`",
        // The type of the argument, a choice of `begin`, `update`, `end` in this order, read
        // through a function that names the field, in a constant of its own.
        ":: t3dd_command :: __macro_support :: is_gesture_phase (type_of_field (| args : & StepArgs | & args . phase))",
        "const fn type_of_field < A , T : :: t3dd_command :: __macro_support :: Reflected > (_field : fn (& A) -> & T ,) -> & 'static :: t3dd_command :: __macro_support :: TypeDesc { T :: TYPE_DESC }",
        "the argument `phase` of the gesture command `demo.drag.run` is a choice of `begin`, \
         `update` and `end`, in this order, without data",
        "the kind of gesture `drag` of the command `demo.drag.run` is outside `[a-z][a-z0-9_]*`",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

#[test]
fn handler_shapes() -> Result<(), String> {
    // In place: the handler says `Unchanged` or `Pending` itself.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}"),
                checked_by = check
            ),
            quote! {
                /// Advance.
                fn step(args: &StepArgs, result: &mut StepDone, ctx: &mut ControlCtx<'_>) -> HandlerResult {
                    Ok(Applied::Unchanged)
                }
            },
        ),
    )?;
    holds(&code, "step (args , out , ctx) }")?;
    holds(
        &code,
        "gate_check : :: core :: option :: Option :: Some (__t3dd_check_step)",
    )?;
    holds(
        &code,
        "fn __t3dd_check_step (registry : & :: t3dd_command :: Registry , args : & dyn :: \
         t3dd_command :: __macro_support :: Reflect , grants : :: t3dd_command :: Grants ,)",
    )?;
    holds(&code, "check (registry , args , grants)")?;
    // Each value is taken as the type it is declared, never converted.
    holds(
        &code,
        "let :: core :: option :: Option :: Some (args) = :: t3dd_command :: __macro_support :: value_as :: < StepArgs > (args) else { return :: core :: result :: Result :: Err (__t3dd_types_mismatch ()) ; } ;",
    )?;
    holds(
        &code,
        "let :: core :: option :: Option :: Some (out) = :: t3dd_command :: __macro_support :: value_as_mut :: < StepDone > (out) else",
    )?;
    for (function, rule) in [
        (
            quote! {
                /// Advance.
                fn step(args: &StepArgs) -> Result<StepDone, CommandError> { todo() }
            },
            "the handler of `demo.sim.step` takes its arguments and its context",
        ),
        (
            quote! {
                /// Advance.
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> StepDone { todo() }
            },
            "the handler of `demo.sim.step` answers `Result<Result type, CommandError>`",
        ),
        (
            quote! {
                /// Advance.
                fn step(args: &StepArgs, result: StepDone, ctx: &mut ControlCtx<'_>) -> HandlerResult { todo() }
            },
            "the handler of `demo.sim.step` writes its result in place: `result: &mut Result type`",
        ),
        (
            quote! {
                /// Advance.
                fn step(args: &mut StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> { todo() }
            },
            "the arguments of `demo.sim.step` are read, never changed",
        ),
        (
            quote! {
                /// Advance.
                fn step<T>(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> { todo() }
            },
            "`step` has a parameter of type or of constant",
        ),
        (
            quote! {
                /// Advance.
                fn step<const N: usize>(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> { todo() }
            },
            "`step` has a parameter of type or of constant",
        ),
        (
            quote! {
                /// Advance.
                fn step(self, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> { todo() }
            },
            "a command is a free function of its module, without `self`",
        ),
        (
            quote! {
                /// Advance.
                async fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> { todo() }
            },
            "`step` is `async`",
        ),
    ] {
        let text = refused(
            module(),
            one_command(
                quote!(
                    name = "demo.sim.step",
                    effect = control,
                    example(args = "{}")
                ),
                function,
            ),
        )?;
        holds(&text, rule)?;
    }
    // By value, a type that is not `Copy` is refused by a check whose text names the rule.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            quote! {
                /// Advance.
                fn step(args: StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    holds(
        &code,
        "the command `demo.sim.step` takes its arguments `{Self}` by value, which are not `Copy`",
    )?;
    holds(&code, "* out = step (__t3dd_copied (args) , ctx) ?")?;
    // A named lifetime is refused, `'_` said: the shims give the arguments and the context
    // lifetimes of their own, which a named one would tie.
    let text = refused(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            quote! {
                /// Advance.
                fn step<'a>(args: &'a StepArgs, ctx: &mut ControlCtx<'a>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    holds(
        &text,
        "`step` names the lifetime `'a`: write `'_` instead; the shims give its arguments, its \
         result and its context lifetimes of their own, never one shared",
    )?;
    // Its twin, with `'_`, is accepted.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            quote! {
                /// Advance.
                fn step(args: &'_ StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    holds(&code, "* out = step (args , ctx) ?")?;
    Ok(())
}

#[test]
fn declaration_needs_its_parts() -> Result<(), String> {
    for (attribute, function, rule) in [
        (
            quote!(effect = control, example(args = "{}")),
            control_step(),
            "the command `step` has no name",
        ),
        (
            quote!(name = "demo.sim.step", example(args = "{}")),
            control_step(),
            "the command `demo.sim.step` has no class of effect",
        ),
        (
            quote!(name = "demo.sim.step", effect = control),
            control_step(),
            "the command `demo.sim.step` shows no example",
        ),
        (
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            quote! {
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            "the command `demo.sim.step` has no description",
        ),
    ] {
        let text = refused(module(), one_command(attribute, function))?;
        holds(&text, rule)?;
    }
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = observe, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// Advance again.
                #[command(name = "demo.sim.step", effect = observe, example(args = "{}"))]
                fn again(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the command `demo.sim.step` is declared twice in the set",
    )?;
    // Two functions that would name one type.
    let text = refused(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                fn foo_bar(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// Read again.
                #[command(name = "demo.sim.list", effect = observe, example(args = "{}"))]
                fn foo__bar(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(
        &text,
        "the functions `foo_bar` and `foo__bar` would both name the type `FooBarCommand`: rename \
         one",
    )?;
    Ok(())
}

#[test]
fn refused_set_says_only_its_refusals() -> Result<(), String> {
    let code = command_set(
        module(),
        one_command(
            quote!(name = "demo.sim.step", effect = control),
            control_step(),
        ),
    )
    .map_err(|error| error.to_string())?;
    let (refusals, rest) = refusals_of(code)?;
    // One refusal, ours: nothing else of the set is written, so the compiler has nothing more
    // to say.
    if refusals.len() != 1 {
        return Err(format!("{} refusals: {refusals:?}", refusals.len()));
    }
    holds(&refusals[0], "the command `demo.sim.step` shows no example")?;
    // The module stays, its functions as written, without their marks.
    holds(&rest, "mod commands {")?;
    holds(
        &rest,
        "Advance the simulation by `steps` fixed steps, then stay paused.",
    )?;
    holds(
        &rest,
        "fn step (args : & StepArgs , ctx : & mut ControlCtx < '_ >)",
    )?;
    holds(
        &rest,
        "fn step_plan (args : & StepArgs , ctx : & ObserveCtx < '_ >)",
    )?;
    lacks(&rest, "# [command")?;
    lacks(&rest, "# [plan]")?;
    lacks(&rest, "static __T3DD_DECL")?;
    lacks(&rest, "static SET")?;
    Ok(())
}

#[test]
fn a_helper_of_a_derivation_is_no_mark() -> Result<(), String> {
    // A parser of command lines derived on a type of the set reads its own `#[command(…)]`.
    let code = written(
        quote!(module = "demo"),
        quote! {
            mod commands {
                #[derive(Parser)]
                #[command(version, about)]
                pub struct Cli {
                    #[command(subcommand)]
                    pub verb: Verb,
                }
            }
        },
    )?;
    holds(&code, "# [command (version , about)] pub struct Cli")?;
    // Posed by a condition, the same.
    let code = written(
        quote!(module = "demo"),
        quote! {
            mod commands {
                #[derive(Parser)]
                #[cfg_attr(feature = "cli", command(version))]
                pub struct Cli;
            }
        },
    )?;
    holds(
        &code,
        "# [cfg_attr (feature = \"cli\" , command (version))]",
    )?;
    // Written with its path, it is a mark, on any type, and refused there.
    let text = refused(
        quote!(module = "demo"),
        quote! {
            mod commands {
                #[derive(Parser)]
                #[t3dd_command::command(name = "demo.sim.step")]
                pub struct Cli;
            }
        },
    )?;
    holds(&text, "`#[command]` marks a function of the set")?;
    Ok(())
}

#[test]
fn a_helper_posed_with_its_derivation_is_no_mark() -> Result<(), String> {
    // The derivation and its helper under one condition, in one attribute, in two, or nested.
    for attributes in [
        quote!(#[cfg_attr(feature = "cli", derive(Parser), command(version))]),
        quote! {
            #[cfg_attr(feature = "cli", derive(Parser))]
            #[cfg_attr(feature = "cli", command(version))]
        },
        quote! {
            #[cfg_attr(feature = "cli", derive(Parser), cfg_attr(unix, command(version)))]
        },
    ] {
        written(
            quote!(module = "demo"),
            quote!(mod commands { #attributes pub struct Cli; }),
        )?;
    }
    // Without the derivation wherever the helper stands, it is a mark, and refused.
    for (item, rule) in [
        (
            quote!(
                #[cfg_attr(feature = "cli", command(version))]
                pub struct Cli;
            ),
            "is not posed by `#[cfg_attr(…)]`",
        ),
        (
            quote! {
                #[cfg_attr(feature = "cli", derive(Parser))]
                #[cfg_attr(unix, command(version))]
                pub struct Cli;
            },
            "is not posed by `#[cfg_attr(…)]`",
        ),
        (
            quote! {
                #[cfg_attr(feature = "cli", derive(Parser))]
                #[command(version)]
                pub struct Cli;
            },
            "`#[command]` marks a function of the set",
        ),
        (
            quote! {
                #[cfg_attr(feature = "cli", derive(Parser), t3dd_command::command(name = "demo.a.b"))]
                pub struct Cli;
            },
            "is not posed by `#[cfg_attr(…)]`",
        ),
        (
            quote! {
                #[cfg_attr(feature = "cli", derive(Parser), command(version))]
                pub trait Cli {}
            },
            "is not posed by `#[cfg_attr(…)]`",
        ),
    ] {
        let text = refused(quote!(module = "demo"), quote!(mod commands { #item }))?;
        holds(&text, rule)?;
    }
    Ok(())
}

#[test]
fn a_condition_that_poses_a_mark_after_a_condition_is_refused() -> Result<(), String> {
    let text = refused(
        quote!(module = "demo"),
        quote! {
            mod commands {
                #[cfg_attr(test, cfg(test), command(name = "demo.sim.step"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(&text, "is not posed by `#[cfg_attr(…)]`")?;
    Ok(())
}

#[test]
fn a_mark_on_any_item_of_a_set_names_the_rule_of_the_set() -> Result<(), String> {
    for item in [
        quote! {
            #[command(name = "demo.sim.step")]
            pub trait Step {}
        },
        quote! {
            #[command(name = "demo.sim.step")]
            pub trait Both = Step;
        },
        quote! {
            #[command(name = "demo.sim.step")]
            pub union Step { a: u32 }
        },
        quote! {
            #[plan]
            step_macro! {}
        },
        quote! {
            #[command(name = "demo.sim.step")]
            extern crate alloc;
        },
        quote! {
            #[command(name = "demo.sim.step")]
            extern "C" {}
        },
    ] {
        let text = refused(quote!(module = "demo"), quote!(mod commands { #item }))?;
        assert!(text.contains("marks a function of the set"), "{text}");
    }
    Ok(())
}

#[test]
fn marks_stand_on_their_items() -> Result<(), String> {
    for (item, rule) in [
        (
            quote! {
                /// Not a command.
                #[command(name = "demo.sim.step")]
                pub struct Step;
            },
            "`#[command]` marks a function of the set",
        ),
        (
            quote! {
                /// Not a topic.
                #[event_topic(name = "demo.sim.stepped")]
                pub struct Stepped;
            },
            "`#[event_topic]` marks a type alias of the payload of the topic",
        ),
        (
            quote! {
                /// Twice.
                #[command(name = "demo.sim.step", effect = observe, example(args = "{}"))]
                #[t3dd_command::plan]
                fn step(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            "`#[plan]` is one mark too many",
        ),
        (
            quote! {
                #[event_topic]
                /// No name.
                pub type Stepped = StepDone;
            },
            "the topic `Stepped` has no name",
        ),
        (
            quote! {
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped = StepDone;
            },
            "the topic `demo.sim.stepped` has no description",
        ),
        (
            quote! {
                /// Generic.
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped<T> = T;
            },
            "the topic `demo.sim.stepped` has one payload, its type known",
        ),
        (
            quote! {
                /// Stepped.
                #[event_topic(name = "demo.sim.stepped", payload = StepDone)]
                pub type Stepped = StepDone;
            },
            "a topic takes `name = \"<domain>.<event>\"`",
        ),
        (
            quote! {
                /// Advance.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                #[cfg(feature = "demo")]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            "a command, a plan or a topic is not conditioned by `cfg`: its declaration would \
             stay in the set when the item goes",
        ),
        (
            quote! {
                /// Stepped.
                #[cfg_attr(test, inline, cfg(feature = "demo"))]
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped = StepDone;
            },
            "a command, a plan or a topic is not conditioned by `cfg`",
        ),
        (
            quote! {
                /// Stepped.
                #[cfg_attr(test, cfg_attr(unix, cfg(feature = "demo")))]
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped = StepDone;
            },
            "a command, a plan or a topic is not conditioned by `cfg`",
        ),
        (
            quote! {
                /// Stepped.
                #[cfg_attr(feature = "demo", event_topic(name = "demo.sim.stepped"))]
                pub type Stepped = StepDone;
            },
            "a mark of the set (`#[command]`, `#[plan]`, `#[event_topic]`) is not posed by \
             `#[cfg_attr(…)]`",
        ),
        (
            quote! {
                /// Advance.
                #[cfg_attr(feature = "demo", t3dd_command::command(name = "demo.sim.get"))]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            "a mark of the set (`#[command]`, `#[plan]`, `#[event_topic]`) is not posed by \
             `#[cfg_attr(…)]`",
        ),
        (
            quote! {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// Stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type StepCommand = StepDone;
            },
            "the function `step` would name the type `StepCommand`, the alias of this topic: \
             rename one",
        ),
        (
            quote! {
                /// Stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped = StepDone;

                /// Stepped again.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SteppedAgain = StepDone;
            },
            "the topic `demo.sim.stepped` is declared twice in the set",
        ),
        (
            quote! {
                /// Stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SimStepped = StepDone;

                /// Stepped, by another way of writing.
                #[event_topic(name = "demo.sim.moved")]
                pub type SIMStepped = StepDone;
            },
            "the topic aliases `SimStepped` and `SIMStepped` would both make the static \
             `SIM_STEPPED`: rename one",
        ),
        (
            quote! {
                /// The set.
                #[event_topic(name = "demo.sim.set")]
                pub type Set = StepDone;
            },
            "the topic alias `Set` would make the static `SET`, which holds the list of the set",
        ),
    ] {
        let text = refused(module(), quote!(mod commands { #item }))?;
        holds(&text, rule)?;
    }
    // A set is an inline module, and takes a module only.
    let text = refused(
        module(),
        quote!(
            mod commands;
        ),
    )?;
    holds(&text, "a set of commands is an inline module")?;
    // A module marked with the keyword of unchecked code is refused too: proven by the test
    // `plain_module_only`, which poses the keyword by its type, never writing it.
    let text = refused(
        quote!(domain = "demo"),
        quote!(
            mod commands {}
        ),
    )?;
    holds(&text, "a set takes `module = \"<name>\"`")?;
    let text = refused(
        module(),
        quote!(
            fn commands() {}
        ),
    )?;
    holds(
        &text,
        "`#[command_set]` marks the inline module of a set of commands",
    )?;
    Ok(())
}

#[test]
fn rules_are_written_once_in_t3dd_command() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.drag.run",
                effect = edit,
                gesture = "drag",
                takes_several_boundaries = false,
                example(args = "{}")
            ),
            quote! {
                /// Drag.
                fn step(args: &StepArgs, ctx: &mut EditCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    // The verb, the field and the bounds are asked of `t3dd_command::grammar`: no module of
    // helpers is written in the crate of the set.
    lacks(&code, "__t3dd_command_checks")?;
    // The one function the expansion writes is the reading of the type of `phase`, which
    // checks nothing itself.
    for rule in [
        "has_field",
        "is_verb",
        "takes_path",
        "is_gesture_phase",
        "is_name_segment",
    ] {
        lacks(&code, &format!("const fn {rule}"))?;
    }
    lacks(&code, "VERBS [")?;
    lacks(&code, "VERBS . len")?;
    holds(
        &code,
        ":: t3dd_command :: __macro_support :: is_verb_segment",
    )?;
    holds(&code, ":: t3dd_command :: __macro_support :: has_field")?;
    Ok(())
}

#[test]
fn raw_capability_is_read_as_its_word() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                requires(r#gpu, window),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(
        &code,
        "requires : :: t3dd_command :: Capabilities :: NONE . with (:: t3dd_command :: \
         Capabilities :: GPU) . with (:: t3dd_command :: Capabilities :: WINDOW)",
    )?;
    Ok(())
}

#[test]
fn derived_names() {
    let ident = |text: &str| syn::Ident::new(text, proc_macro2::Span::call_site());
    assert_eq!(marker_name(&ident("step")), "StepCommand");
    assert_eq!(marker_name(&ident("set_counter")), "SetCounterCommand");
    assert_eq!(
        marker_name(&syn::Ident::new_raw("move", proc_macro2::Span::call_site())),
        "MoveCommand"
    );
    assert_eq!(topic_static(&ident("CounterChanged")), "COUNTER_CHANGED");
    assert_eq!(
        topic_static(&ident("HttpServerStarted")),
        "HTTP_SERVER_STARTED"
    );
    assert_eq!(topic_static(&ident("HTTPStarted")), "HTTP_STARTED");
    assert_eq!(topic_static(&ident("Step2Done")), "STEP2_DONE");
}

/// The code a type attribute writes, or its refusal.
fn typed(role: Role, arguments: TokenStream, item: TokenStream) -> Result<String, String> {
    command_type(role, arguments, item)
        .map(|code| code.to_string())
        .map_err(|error| error.to_string())
}

#[test]
fn command_types_pose_the_reflection_only() -> Result<(), String> {
    let item = quote! {
        #[reflect(name = "demo.step_args", default)]
        #[derive(Clone, Default)]
        pub struct StepArgs {
            /// Number of steps.
            #[reflect(range(1..=100_000))]
            pub steps: u32,
        }
    };
    let code = typed(Role::Args, TokenStream::new(), item.clone())?;
    // The derivation, named through `t3dd_command`, and told to name the reflection so.
    holds(
        &code,
        "# [derive (:: t3dd_command :: __macro_support :: Reflect)] # [reflect (crate = \
         \"::t3dd_command::__macro_support\")] # [reflect (name = \"demo.step_args\" , default)]",
    )?;
    holds(
        &code,
        "< StepArgs as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC . default_value . is_some ()",
    )?;
    holds(
        &code,
        "the arguments `StepArgs` have no starting value, which the reader fills",
    )?;
    let code = typed(Role::Result, TokenStream::new(), item.clone())?;
    holds(
        &code,
        "the result `StepArgs` has no starting value, which the handler fills",
    )?;
    for (role, arguments, item, rule) in [
        (
            Role::Args,
            quote!(name = "x"),
            item.clone(),
            "`#[command_args]` takes nothing",
        ),
        (
            Role::Result,
            TokenStream::new(),
            quote!(
                pub struct Pair<T> {
                    pub a: T,
                }
            ),
            "the result `Pair` has no parameter of type",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote!(
                pub union Bits {
                    pub a: u32,
                }
            ),
            "the arguments of a command: a structure or an enumeration",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote! {
                #[reflect(crate = "::elsewhere", name = "demo.step_args", default)]
                #[derive(Default)]
                pub struct Elsewhere { pub a: u32 }
            },
            "`#[command_args]` names the reflection through `t3dd_command` itself, so that the \
             crate of `Elsewhere` depends on it alone: remove `crate = …`",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote! {
                #[derive(Default, t3dd_command::Reflect)]
                pub struct Twice { pub a: u32 }
            },
            "`#[command_args]` poses the derivation of the reflection: remove `Reflect`",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote! {
                pub struct Label {
                    #[reflect(length(1..=64), untrusted)]
                    pub label: String,
                }
            },
            "`untrusted` says how far a text of a result is to be trusted",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote! {
                pub enum Choice {
                    Named(#[reflect(trusted)] String),
                }
            },
            "`trusted` says how far a text of a result is to be trusted",
        ),
        (
            Role::Args,
            TokenStream::new(),
            quote! {
                pub struct Drag {
                    pub x: f64,
                    #[reflect(skip)]
                    pub cache: u32,
                }
            },
            "`skip` leaves a field out of the walk; the arguments of `Drag` are kept from one \
             call to the next",
        ),
        (
            Role::Result,
            TokenStream::new(),
            quote! {
                pub enum Seen {
                    Value(#[reflect(skip)] u32),
                }
            },
            "`skip` leaves a field out of the walk; the result of `Seen` is kept from one call \
             to the next",
        ),
    ] {
        let text = typed(role, arguments, item).err().ok_or("accepted")?;
        holds(&text, rule)?;
    }
    // A result says how far its texts are to be trusted: the keys pass to the reflection.
    let code = typed(
        Role::Result,
        TokenStream::new(),
        quote! {
            pub struct Label {
                #[reflect(untrusted)]
                pub label: String,
                #[reflect(trusted)]
                pub code: String,
            }
        },
    )?;
    holds(&code, "# [reflect (untrusted)] pub label : String")?;
    holds(&code, "# [reflect (trusted)] pub code : String")?;
    holds(
        &code,
        "# [reflect (crate = \"::t3dd_command::__macro_support\")] pub struct Label",
    )?;
    Ok(())
}

#[test]
fn only_what_run_sent_plays_is_sendable() -> Result<(), String> {
    let sendable = "SystemSendable for StepCommand";
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&code, sendable)?;
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.walk.run",
                play = input,
                alloc_free,
                example(args = "{}")
            ),
            walk(),
        ),
    )?;
    holds(&code, sendable)?;
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                scope = global,
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    lacks(&code, sendable)?;
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.get",
                effect = observe,
                example(args = "{}")
            ),
            quote! {
                /// Read.
                fn step(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
        ),
    )?;
    lacks(&code, sendable)?;
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.bake.run",
                effect = control,
                phase = background,
                example(args = "{}")
            ),
            quote! {
                /// Bake.
                fn step(args: &StepArgs, result: &mut StepDone, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError> {
                    Ok(JobStep::Done)
                }
            },
        ),
    )?;
    lacks(&code, sendable)?;
    Ok(())
}

#[test]
fn expansion_names_only_t3dd_command() -> Result<(), String> {
    let mut codes = vec![
        written(
            module(),
            one_command(
                quote!(
                    name = "demo.walk.run",
                    play = input,
                    alloc_free,
                    example(args = "{}")
                ),
                walk(),
            ),
        )?,
        written(
            module(),
            one_command(
                quote!(
                    name = "demo.drag.run",
                    effect = edit,
                    gesture = "drag",
                    takes_several_boundaries = false,
                    deprecated(replaced_by = "demo.drag.set", until = "P3"),
                    example(args = "{}")
                ),
                quote! {
                    /// Drag.
                    fn step(args: &StepArgs, ctx: &mut EditCtx<'_>) -> Result<StepDone, CommandError> {
                        Ok(StepDone::default())
                    }
                },
            ),
        )?,
        written(
            module(),
            quote! {
                mod commands {
                    /// Stepped.
                    #[event_topic(name = "demo.sim.stepped")]
                    pub type Stepped = StepDone;
                }
            },
        )?,
    ];
    for role in [Role::Args, Role::Result] {
        codes.push(typed(
            role,
            TokenStream::new(),
            quote!(
                pub struct Pair {
                    pub a: u32,
                }
            ),
        )?);
    }
    for code in &codes {
        for foreign in [":: t3dd_reflect", ":: t3dd_base", ":: t3dd_command_macros"] {
            lacks(code, foreign)?;
        }
        holds(code, ":: t3dd_command :: __macro_support ::")?;
    }
    Ok(())
}

#[test]
fn refused_argument_of_the_set_keeps_its_module() -> Result<(), String> {
    let code = command_set(
        quote!(modul = "demo"),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                example(args = "{}")
            ),
            control_step(),
        ),
    )
    .map_err(|error| error.to_string())?;
    let (refusals, rest) = refusals_of(code)?;
    // One refusal, ours: the module stays, so a call to its functions still resolves.
    if refusals.len() != 1 {
        return Err(format!("{} refusals: {refusals:?}", refusals.len()));
    }
    holds(&refusals[0], "a set takes `module = \"<name>\"`")?;
    holds(
        &rest,
        "fn step (args : & StepArgs , ctx : & mut ControlCtx < '_ >)",
    )?;
    lacks(&rest, "# [command")?;
    lacks(&rest, "static SET")?;
    Ok(())
}

#[test]
fn condition_that_poses_no_condition_nor_mark_passes() -> Result<(), String> {
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                #[cfg_attr(test, inline)]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// Stepped.
                #[cfg_attr(docsrs, doc(alias = "moved"), cfg_attr(unix, must_use))]
                #[event_topic(name = "demo.sim.stepped")]
                pub type Stepped = StepDone;
            }
        },
    )?;
    holds(&code, "# [cfg_attr (test , inline)] fn get")?;
    holds(&code, "static STEPPED")?;
    Ok(())
}

#[test]
fn names_of_the_expansion_stay_out_of_the_way() -> Result<(), String> {
    // A command named `copied`, its arguments by value of a type `CopiedArguments`: the
    // expansion's own copy is `__t3dd_copied`, its rule `__T3ddCopiedArguments`.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Copy.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                fn copied(args: CopiedArguments, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(&code, "* out = copied (__t3dd_copied (args) , ctx) ?")?;
    holds(
        &code,
        "const fn __t3dd_copied < T : __T3ddCopiedArguments > (value : & T) -> T",
    )?;
    lacks(&code, "fn copied <")?;
    lacks(&code, "trait CopiedArguments")?;
    Ok(())
}

#[test]
fn functions_apart_by_case_alone_have_declarations_apart() -> Result<(), String> {
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                fn stepA(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// List.
                #[command(name = "demo.sim.list", effect = observe, example(args = "{}"))]
                fn stepa(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    // Each static lives in the value of its own `__T3DD_DECL`: no name of the module holds it.
    holds(&code, "for StepACommand")?;
    holds(&code, "for StepaCommand")?;
    lacks(&code, "__T3DD_COMMAND")?;
    if compact(&code).matches("static__T3DD_DECL:").count() != 2 {
        return Err(format!("two scoped statics expected: {code}"));
    }
    Ok(())
}

#[test]
fn plain_module_only() -> Result<(), String> {
    // The keyword of unchecked code is posed by its type, never written here.
    let mut module_item: syn::ItemMod = syn::parse2(quote!(
        mod commands {}
    ))
    .map_err(|error| error.to_string())?;
    module_item.unsafety = Some(Default::default());
    let text = refused(module(), quote!(#module_item))?;
    holds(&text, "a set of commands is a plain module")?;
    Ok(())
}

#[test]
fn condition_is_read_whatever_its_predicate_and_its_item() -> Result<(), String> {
    let condition = "a command, a plan or a topic is not conditioned by `cfg`";
    let mark = "a mark of the set (`#[command]`, `#[plan]`, `#[event_topic]`) is not posed by \
                `#[cfg_attr(…)]`";
    for (item, rule) in [
        (
            quote! {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                #[cfg_attr(true, cfg(feature = "demo"))]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            condition,
        ),
        (
            quote! {
                /// Read.
                #[cfg_attr(false, command(name = "demo.sim.get", effect = observe))]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            },
            mark,
        ),
        (
            quote! {
                /// Not a topic.
                #[cfg_attr(feature = "demo", event_topic(name = "demo.sim.stepped"))]
                pub struct Stepped;
            },
            mark,
        ),
        (
            quote! {
                /// Not a topic.
                #[cfg_attr(feature = "demo", event_topic(name = "demo.sim.stepped"))]
                pub const STEPPED: u32 = 1;
            },
            mark,
        ),
    ] {
        let text = refused(module(), quote!(mod commands { #item }))?;
        holds(&text, rule)?;
    }
    // A comma inside the predicate is the predicate's.
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Read.
                #[command(name = "demo.sim.get", effect = observe, example(args = "{}"))]
                #[cfg_attr(all(unix, test), inline)]
                fn get(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }
            }
        },
    )?;
    holds(&code, "# [cfg_attr (all (unix , test) , inline)] fn get")?;
    Ok(())
}

#[test]
fn path_of_the_support_is_said_once() {
    assert_eq!(compact(&reflect_crate().to_string()), MACRO_SUPPORT);
}

#[test]
fn an_end_names_its_command_after_pending_by_the_path_of_its_name() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                phase = immediate,
                scope = global,
                switches_module = "name",
                ending(
                    done = "demo.sim.stepped",
                    answer = STEP_ANSWER,
                    after_pending = GetOutcomeCommand::NAME
                ),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&code, "after_pending : GetOutcomeCommand :: NAME ,")?;
    // Neither a number nor a call is a name or the path of one.
    for value in [quote!(1), quote!(GetOutcomeCommand::name())] {
        let refused = written(
            module(),
            one_command(
                quote!(
                    name = "demo.sim.step",
                    effect = control,
                    phase = immediate,
                    scope = global,
                    switches_module = "name",
                    ending(
                        done = "demo.sim.stepped",
                        answer = STEP_ANSWER,
                        after_pending = #value
                    ),
                    example(args = "{}")
                ),
                control_step(),
            ),
        );
        match refused {
            Err(refusal) => holds(
                &refusal,
                "`after_pending` takes the name of the command or the path",
            )?,
            Ok(code) => return Err(format!("`{value}` after pending is written: {code}")),
        }
    }
    Ok(())
}

#[test]
fn a_switch_names_its_module_and_an_end_its_topics() -> Result<(), String> {
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                phase = immediate,
                scope = global,
                switches_module = "name",
                ending(
                    done = "demo.sim.stepped",
                    failed = "demo.sim.stuck",
                    answer = STEP_ANSWER,
                    after_pending = "demo.sim.get_outcome"
                ),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    for part in [
        "switches_module : :: core :: option :: Option :: Some (\"name\")",
        "ending : :: core :: option :: Option :: Some (& __T3DD_ENDING)",
        "static __T3DD_ENDING : :: t3dd_command :: EndingDecl = :: t3dd_command :: EndingDecl { done : \"demo.sim.stepped\" , failed : :: core :: option :: Option :: Some (\"demo.sim.stuck\") , answer : & STEP_ANSWER , after_pending : \"demo.sim.get_outcome\" , }",
        ":: t3dd_command :: __macro_support :: has_field (< StepArgs as :: t3dd_command :: __macro_support :: Reflected > :: TYPE_DESC , \"name\")",
        "the command `demo.sim.step` switches the module its argument `name` names",
    ] {
        holds(&code, part)?;
    }
    // An end that cannot fail says no topic of failure.
    let code = written(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                phase = immediate,
                scope = global,
                ending(
                    done = "demo.sim.stepped",
                    answer = STEP_ANSWER,
                    after_pending = "demo.sim.get_outcome"
                ),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&code, "failed : :: core :: option :: Option :: None")?;
    lacks(&code, "switches_module")?;
    // Played at a boundary, the gate would not see its answer: refused.
    let refusal = refused(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                ending(
                    done = "demo.sim.stepped",
                    answer = STEP_ANSWER,
                    after_pending = "demo.sim.get_outcome"
                ),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&refusal, "the end of `demo.sim.step` is an event")?;
    // Of the scope of a track, though played at once: the request it deposits is the host's,
    // of no track; refused.
    let refusal = refused(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                phase = immediate,
                ending(
                    done = "demo.sim.stepped",
                    answer = STEP_ANSWER,
                    after_pending = "demo.sim.get_outcome"
                ),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&refusal, "a global control command played at once")?;
    // An end that does not say how it is answered: refused.
    let refusal = refused(
        module(),
        one_command(
            quote!(
                name = "demo.sim.step",
                effect = control,
                phase = immediate,
                ending(done = "demo.sim.stepped"),
                example(args = "{}")
            ),
            control_step(),
        ),
    )?;
    holds(&refusal, "an end by an event says its topic")?;
    Ok(())
}

#[test]
fn a_set_that_gathers_its_markers_makes_them_public_and_its_functions_stay() -> Result<(), String> {
    let attribute = quote!(
        name = "demo.sim.step",
        effect = control,
        example(args = "{}")
    );
    let code = written(
        quote!(module = "demo", markers),
        one_command(attribute.clone(), control_step()),
    )?;
    holds(&code, "pub enum StepCommand { }")?;
    holds(
        &code,
        "pub mod markers { pub use super :: { StepCommand } ; }",
    )?;
    holds(&code, "fn step (args : & StepArgs")?;
    lacks(&code, "pub fn step (")?;
    // Without the key, the marker keeps the visibility of its function, and no module is written.
    let code = written(module(), one_command(attribute, control_step()))?;
    lacks(&code, "pub enum StepCommand")?;
    lacks(&code, "mod markers")
}

#[test]
fn a_set_that_gathers_its_markers_without_a_command_is_refused() -> Result<(), String> {
    let refused = written(
        quote!(module = "demo", markers),
        quote! {
            mod commands {
                /// The simulation stepped.
                #[event_topic(name = "demo.sim.stepped")]
                pub type SimStepped;
            }
        },
    );
    match refused {
        Err(refusal) => holds(
            &refusal,
            "`markers` gathers the markers of the commands of the set, and it has none",
        ),
        Ok(code) => Err(format!(
            "a set with `markers` and no command is written: {code}"
        )),
    }
}

#[test]
fn a_description_of_several_lines_in_one_attribute_has_its_paragraphs() -> Result<(), String> {
    use crate::attrs::Description;
    use syn::parse::Parser;
    let cases = [
        "/** Steps the simulation.\n *\n * Once per image. */",
        "/**\n    Steps the simulation.\n\n    Once per image.\n*/",
        "#[doc = \"Steps the simulation.\\n\\nOnce per image.\"]",
        "/// Steps the simulation.\n///\n/// Once per image.",
    ];
    for written in cases {
        let attrs = syn::Attribute::parse_outer
            .parse_str(written)
            .map_err(|error| format!("{written}: {error}"))?;
        let description = Description::read(&attrs).ok_or(written)?;
        assert_eq!(description.summary, "Steps the simulation.", "{written}");
        assert_eq!(description.details, "Once per image.", "{written}");
    }
    Ok(())
}

#[test]
fn a_plan_of_other_arguments_is_refused_in_words() -> Result<(), String> {
    let code = written(
        module(),
        quote! {
            mod commands {
                /// Advance.
                #[command(name = "demo.sim.step", effect = control, example(args = "{}"))]
                fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError> {
                    Ok(StepDone::default())
                }

                /// What it would change.
                #[plan]
                fn step_plan(args: &OtherArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
                    Ok(Plan::default())
                }
            }
        },
    )?;
    // The compiler checks the rule: the plan's type against the command's, in words.
    holds(
        &code,
        "the plan `step_plan` takes the arguments `{Self}`, its command `demo.sim.step` takes \
         `{A}`: a plan reads the arguments of its command",
    )?;
    holds(
        &code,
        "__t3dd_same_arguments :: < OtherArgs , StepArgs > ()",
    )?;
    // The plan's arguments are downcast to its own type: no bare mismatch beside the rule.
    holds(&code, "value_as :: < OtherArgs > (args) else")?;
    Ok(())
}
