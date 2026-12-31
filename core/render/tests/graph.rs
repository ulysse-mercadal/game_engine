//! Checks and ordering of pipelines, without a GPU.

use render::Problem;
use render::graph::{Capabilities, Plan, Slot, compile};
use render_api::wgpu::{Features, Limits, TextureFormat, TextureUsages};
use render_api::{
    BufferDesc, Format, InputKind, InputPort, NodeDesc, Output, OutputPort, Pipeline, Size,
    TextureDesc, TextureKind, TextureWrite, Value, ValuePort, ValueType,
};
use serde_json::json;
use std::collections::BTreeMap;

const COLOR: TextureFormat = TextureFormat::Rgba16Float;

/// Node kinds of these tests: the settings are not used, the kind says it all.
///
/// # Arguments
///
/// * `kind` - Kind of the node.
fn describe(kind: &str) -> NodeDesc {
    match kind {
        "draw" => node(
            &[],
            &[
                ("color", new(COLOR)),
                ("depth", new(TextureFormat::Depth32Float)),
            ],
        ),
        "filter" => node(&["source"], &[("color", like_source(1.0))]),
        "half" => node(&["source"], &[("color", like_source(0.5))]),
        "mix" => node(&["a", "b"], &[("color", new(COLOR))]),
        "overlay" => node(&["target"], &[("color", updated("target"))]),
        "accumulate" => NodeDesc {
            values: vec![ValuePort {
                name: "amount".into(),
                kind: ValueType::Float,
                default: Value::Number(0.5),
            }],
            ..node(&["source", "history"], &[("color", like_source(1.0))])
        },
        "ids" => node(&[], &[("color", new(TextureFormat::R32Uint))]),
        "signed" => node(&[], &[("color", new(TextureFormat::Rgba8Sint))]),
        "count" => node(&[], &[("buffer", Output::Buffer(BufferDesc { size: 16 }))]),
        "huge" => node(&[], &[("color", exact([100_000, 1]))]),
        "rays" => NodeDesc {
            features: Features::EXPERIMENTAL_RAY_QUERY,
            ..node(&[], &[("color", new(COLOR))])
        },
        _ => panic!("unknown test kind {kind}"),
    }
}

/// A node whose inputs are all required textures.
///
/// # Arguments
///
/// * `inputs` - Name of each input.
/// * `outputs` - Name and content of each output.
fn node(inputs: &[&str], outputs: &[(&str, Output)]) -> NodeDesc {
    let input = |name: &&str| InputPort {
        name: (*name).into(),
        kind: InputKind::Texture(TextureKind::Float),
        optional: false,
    };
    let output = |(name, content): &(&str, Output)| OutputPort {
        name: (*name).into(),
        content: content.clone(),
    };
    NodeDesc {
        inputs: inputs.iter().map(input).collect(),
        outputs: outputs.iter().map(output).collect(),
        ..NodeDesc::default()
    }
}

/// A texture drawn by the node.
///
/// # Arguments
///
/// * `format` - Format of the texture.
/// * `size` - Size of the texture.
fn texture(format: Format, size: Size) -> Output {
    Output::Texture(TextureDesc {
        format,
        size,
        write: TextureWrite::Attachment,
    })
}

/// A texture as large as the image.
///
/// # Arguments
///
/// * `format` - Format of the texture.
fn new(format: TextureFormat) -> Output {
    texture(Format::Exact(format), Size::Viewport { scale: 1.0 })
}

/// A color texture of a fixed size.
///
/// # Arguments
///
/// * `width` - Width in pixels.
/// * `height` - Height in pixels.
fn exact([width, height]: [u32; 2]) -> Output {
    texture(Format::Exact(COLOR), Size::Exact { width, height })
}

/// A texture that follows the input `source`.
///
/// # Arguments
///
/// * `scale` - Size, compared to the input.
fn like_source(scale: f32) -> Output {
    let input = "source".to_owned();
    texture(Format::Input(input.clone()), Size::Input { input, scale })
}

/// An input that the node draws over.
///
/// # Arguments
///
/// * `input` - Name of the input.
fn updated(input: &str) -> Output {
    Output::Updated {
        input: input.into(),
        write: TextureWrite::Attachment,
    }
}

/// A pipeline without parameters.
///
/// # Arguments
///
/// * `nodes` - Nodes, as in a pipeline file.
/// * `output` - Link to the final image.
fn pipeline(nodes: serde_json::Value, output: &str) -> Pipeline {
    pipeline_with(json!({}), nodes, output)
}

/// A pipeline with parameters.
///
/// # Arguments
///
/// * `parameters` - Parameters, as in a pipeline file.
/// * `nodes` - Nodes, as in a pipeline file.
/// * `output` - Link to the final image.
fn pipeline_with(
    parameters: serde_json::Value,
    nodes: serde_json::Value,
    output: &str,
) -> Pipeline {
    let text = json!({ "version": 1, "parameters": parameters, "nodes": nodes, "output": output });
    Pipeline::from_text(&text.to_string()).expect("the test pipeline is well written")
}

/// Compiles a pipeline for an image of 800 by 600 pixels.
///
/// # Arguments
///
/// * `pipeline` - Pipeline to compile.
fn plan(pipeline: &Pipeline) -> Result<Plan, Vec<(Option<String>, Problem)>> {
    let nodes: BTreeMap<_, _> = pipeline
        .nodes
        .iter()
        .map(|(name, node)| (name.clone(), describe(&node.kind)))
        .collect();
    let capabilities = Capabilities {
        features: Features::empty(),
        ..Capabilities::default()
    };
    compile(
        pipeline,
        &nodes,
        &pipeline.parameters,
        &capabilities,
        [800, 600],
    )
    .map_err(|errors| {
        let errors = errors.into_iter();
        errors.map(|error| (error.node, error.problem)).collect()
    })
}

/// The passes of a plan, in order. A repeated node has the number of the pass after its
/// name.
///
/// # Arguments
///
/// * `plan` - Plan to look at.
fn names(plan: &Plan) -> Vec<String> {
    let name = |step: &render::graph::Step| match step.id.iteration {
        0 => step.id.node.clone(),
        iteration => format!("{}#{iteration}", step.id.node),
    };
    plan.steps.iter().map(name).collect()
}

/// The only error expected, on one node.
///
/// # Arguments
///
/// * `node` - Name of the node.
/// * `problem` - What is wrong with it.
fn on(node: &str, problem: Problem) -> Vec<(Option<String>, Problem)> {
    vec![(Some(node.into()), problem)]
}

/// Size of a texture of the plan.
///
/// # Arguments
///
/// * `plan` - Plan to look at.
/// * `resource` - Index of the texture.
fn size_of(plan: &Plan, resource: usize) -> [u32; 2] {
    match plan.resources[resource].desc {
        render::graph::ResourceDesc::Texture(texture) => texture.size,
        render::graph::ResourceDesc::Buffer(_) => panic!("not a texture"),
    }
}

#[test]
fn passes_run_after_what_they_read() {
    let plan = plan(&pipeline(
        json!({
            "a_last": { "kind": "filter", "inputs": { "source": "b_middle.color" } },
            "b_middle": { "kind": "filter", "inputs": { "source": "c_first.color" } },
            "c_first": { "kind": "draw" },
        }),
        "a_last.color",
    ));
    assert_eq!(names(&plan.unwrap()), ["c_first", "b_middle", "a_last"]);
}

#[test]
fn passes_that_contribute_nothing_are_removed() {
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "useless": { "kind": "filter", "inputs": { "source": "scene.color" } },
        }),
        "scene.color",
    ));
    assert_eq!(names(&plan.unwrap()), ["scene"]);
}

#[test]
fn a_cycle_is_refused_and_named() {
    let result = plan(&pipeline(
        json!({
            "a": { "kind": "filter", "inputs": { "source": "b.color" } },
            "b": { "kind": "filter", "inputs": { "source": "a.color" } },
        }),
        "a.color",
    ));
    let expected = on("a", Problem::Cycle(vec!["a".into(), "b".into()]));
    assert_eq!(result.unwrap_err(), expected);
}

#[test]
fn a_node_can_read_its_own_previous_image() {
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "taa": { "kind": "accumulate", "inputs": {
                "source": "scene.color", "history": "taa.color@previous"
            } },
        }),
        "taa.color",
    ))
    .unwrap();
    assert_eq!(names(&plan), ["scene", "taa"]);
    assert_eq!(plan.resources[plan.output.resource].slot, Slot::History);
    let (_, history) = &plan.steps[1].inputs[1];
    assert!(history.previous);
    assert_eq!(history.resource, plan.output.resource);
}

#[test]
fn a_pass_only_read_by_the_next_frame_still_runs() {
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "saved": { "kind": "filter", "inputs": { "source": "mixed.color" } },
            "mixed": { "kind": "mix", "inputs": {
                "a": "scene.color", "b": "saved.color@previous"
            } },
        }),
        "mixed.color",
    ));
    assert_eq!(names(&plan.unwrap()), ["scene", "mixed", "saved"]);
}

#[test]
fn a_repeated_node_reads_its_own_result() {
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "shrink": {
                "kind": "half",
                "inputs": { "source": "scene.color" },
                "repeat": { "times": 3, "output": "color", "input": "source" }
            },
        }),
        "shrink.color",
    ))
    .unwrap();
    assert_eq!(names(&plan), ["scene", "shrink", "shrink#1", "shrink#2"]);
    assert_eq!(size_of(&plan, plan.output.resource), [100, 75]);
}

#[test]
fn a_node_that_is_off_is_bypassed() {
    let build = |bloom: bool| {
        plan(&pipeline_with(
            json!({ "bloom": bloom }),
            json!({
                "scene": { "kind": "draw" },
                "bloom": {
                    "kind": "filter",
                    "inputs": { "source": "scene.color" },
                    "when": "bloom",
                    "bypass": { "color": "source" }
                },
                "tonemap": { "kind": "filter", "inputs": { "source": "bloom.color" } },
            }),
            "tonemap.color",
        ))
    };
    assert_eq!(names(&build(true).unwrap()), ["scene", "bloom", "tonemap"]);
    assert_eq!(names(&build(false).unwrap()), ["scene", "tonemap"]);
}

#[test]
fn reading_a_node_that_is_off_without_bypass_is_an_error() {
    let result = plan(&pipeline_with(
        json!({ "bloom": false }),
        json!({
            "scene": { "kind": "draw", "when": "bloom" },
            "tonemap": { "kind": "filter", "inputs": { "source": "scene.color" } },
        }),
        "tonemap.color",
    ));
    let expected = Problem::SourceOff {
        input: "source".into(),
        link: "scene.color".parse().unwrap(),
    };
    assert_eq!(result.unwrap_err(), on("tonemap", expected));
}

#[test]
fn a_node_nobody_uses_cannot_stop_the_pipeline() {
    let plan = plan(&pipeline_with(
        json!({ "extra": false }),
        json!({
            "scene": { "kind": "draw" },
            "extra": { "kind": "draw", "when": "extra" },
            "debug": { "kind": "filter", "inputs": { "source": "extra.color" } },
        }),
        "scene.color",
    ));
    assert_eq!(names(&plan.unwrap()), ["scene"]);
}

/// A trail that is off, and replaced by the previous image of the scene.
///
/// # Arguments
///
/// * `output` - Link to the final image.
fn replaced_by_the_past(output: &str) -> Result<Plan, Vec<(Option<String>, Problem)>> {
    plan(&pipeline_with(
        json!({ "on": false }),
        json!({
            "scene": { "kind": "draw" },
            "trail": {
                "kind": "filter",
                "inputs": { "source": "scene.color@previous" },
                "when": "on",
                "bypass": { "color": "source" }
            },
        }),
        output,
    ))
}

#[test]
fn a_bypass_keeps_the_delay_of_its_input() {
    let plan = replaced_by_the_past("trail.color").unwrap();
    assert_eq!(names(&plan), ["scene"]);
    assert!(plan.output.previous);
    assert_eq!(plan.resources[plan.output.resource].slot, Slot::History);
    let too_old = Problem::TooOld("scene.color@previous".parse().unwrap());
    let result = replaced_by_the_past("trail.color@previous");
    assert_eq!(result.unwrap_err(), [(None, too_old)]);
}

#[test]
fn mistakes_of_a_plugin_are_not_blamed_on_the_pipeline() {
    let two_outputs = [("color", new(COLOR)), ("color", new(COLOR))];
    let wrong_default = NodeDesc {
        values: vec![ValuePort {
            name: "amount".into(),
            kind: ValueType::Float,
            default: Value::Bool(true),
        }],
        ..node(&[], &[("color", new(COLOR))])
    };
    let negative = texture(Format::Exact(COLOR), Size::Viewport { scale: -1.0 });
    for (desc, expected) in [
        (node(&["a", "a"], &[]), "two inputs are named `a`"),
        (node(&[], &two_outputs), "two outputs are named `color`"),
        (node(&[], &[("color", updated("a"))]), "not an input"),
        (
            node(&[], &[("color", like_source(1.0))]),
            "follows `source`",
        ),
        (node(&[], &[("color", exact([0, 4]))]), "has no pixel"),
        (node(&[], &[("color", negative)]), "scale of -1"),
        (wrong_default, "default of another type"),
    ] {
        let pipeline = pipeline(json!({ "a": { "kind": "any" } }), "a.color");
        let nodes = BTreeMap::from([("a".to_owned(), desc)]);
        let capabilities = Capabilities::default();
        let result = compile(&pipeline, &nodes, &BTreeMap::new(), &capabilities, [8, 8]);
        let errors = result.unwrap_err();
        assert!(errors[0].to_string().contains(expected), "{}", errors[0]);
    }
}

#[test]
fn an_error_is_not_repeated_by_what_follows_it() {
    let errors = plan(&pipeline(
        json!({
            "a": { "kind": "filter", "inputs": { "source": "b.color@previous" } },
            "b": { "kind": "filter", "inputs": { "source": "a.color" } },
        }),
        "b.color",
    ))
    .unwrap_err();
    let expected = Problem::NothingToFollow {
        output: "color".into(),
        input: "source".into(),
    };
    assert_eq!(errors, on("a", expected));
}

#[test]
fn nodes_that_are_off_and_bypass_each_other_lead_nowhere() {
    let off = |other: &str| {
        json!({
            "kind": "filter",
            "inputs": { "source": format!("{other}.color") },
            "when": "on",
            "bypass": { "color": "source" }
        })
    };
    let result = plan(&pipeline_with(
        json!({ "on": false }),
        json!({ "a": off("b"), "b": off("a") }),
        "a.color",
    ));
    assert!(matches!(
        result.unwrap_err()[..],
        [(None, Problem::SourceOff { .. })]
    ));
}

#[test]
fn a_texture_is_changed_in_place_after_its_other_readers() {
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "overlay": { "kind": "overlay", "inputs": { "target": "scene.color" } },
            "reader": { "kind": "filter", "inputs": { "source": "scene.color" } },
            "z": { "kind": "mix", "inputs": { "a": "overlay.color", "b": "reader.color" } },
        }),
        "z.color",
    ))
    .unwrap();
    assert_eq!(names(&plan), ["scene", "reader", "overlay", "z"]);
    let overlay = &plan.steps[2];
    assert_eq!(overlay.inputs[0].1, overlay.outputs[0].1);
}

#[test]
fn what_was_changed_in_place_cannot_be_read_later() {
    let update = |inputs, output| {
        plan(&pipeline(
            json!({
                "scene": { "kind": "draw" },
                "one": { "kind": "overlay", "inputs": { "target": "scene.color" } },
                "two": { "kind": "overlay", "inputs": { "target": "scene.color" } },
                "z": { "kind": "mix", "inputs": inputs },
            }),
            output,
        ))
        .unwrap_err()
    };
    let error = |by: &str, link: &str| Problem::ReadAfterUpdate {
        output: link.parse().unwrap(),
        by: by.into(),
    };
    let twice = update(json!({ "a": "one.color", "b": "two.color" }), "z.color");
    assert_eq!(twice, on("two", error("one", "scene.color")));

    let previous = update(
        json!({ "a": "one.color", "b": "scene.color@previous" }),
        "z.color",
    );
    assert_eq!(previous, on("z", error("one", "scene.color@previous")));
}

#[test]
fn an_image_from_the_previous_frame_cannot_be_changed() {
    let result = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "over": { "kind": "overlay", "inputs": { "target": "scene.color@previous" } },
        }),
        "over.color",
    ));
    let expected = on("over", Problem::UpdatesPrevious("target".into()));
    assert_eq!(result.unwrap_err(), expected);
}

#[test]
fn textures_are_reused_once_nobody_reads_them() {
    let filter = |source: &str| json!({ "kind": "filter", "inputs": { "source": source } });
    let plan = plan(&pipeline(
        json!({
            "scene": { "kind": "draw" },
            "a": filter("scene.color"),
            "b": filter("a.color"),
            "c": filter("b.color"),
            "d": filter("c.color"),
        }),
        "d.color",
    ))
    .unwrap();
    let colors_that_take_turns = 2;
    let depth_that_nobody_reads = 1;
    let expected = colors_that_take_turns + depth_that_nobody_reads;
    assert_eq!(plan.textures.len(), expected);
    for step in &plan.steps {
        for (_, read) in &step.inputs {
            for (_, written) in &step.outputs {
                let slot = |access: &render::graph::Access| plan.resources[access.resource].slot;
                assert_ne!(slot(read), slot(written));
            }
        }
    }
}

#[test]
fn every_mistake_is_reported() {
    let errors = plan(&pipeline(
        json!({
            "a": {
                "kind": "accumulate",
                "inputs": { "source": "nobody.color", "wrong": "b.color" },
                "values": { "amount": true, "other": 1.0 }
            },
            "b": {
                "kind": "filter",
                "inputs": { "source": "a.color" },
                "when": "missing",
                "repeat": { "times": 0, "output": "color", "input": "source" }
            },
        }),
        "b.nothing",
    ))
    .unwrap_err();
    let on = |node: &str, problem| (Some(node.to_owned()), problem);
    let expected = [
        on("a", Problem::UnknownLink("nobody.color".parse().unwrap())),
        on("a", Problem::UnknownInput("wrong".into())),
        on("a", Problem::MissingInput("history".into())),
        on(
            "a",
            Problem::WrongValue {
                name: "amount".into(),
                value: Value::Bool(true),
            },
        ),
        on("a", Problem::UnknownValue("other".into())),
        on("b", Problem::UnknownParameter("missing".into())),
        on("b", Problem::WrongRepeat { times: 0 }),
        (None, Problem::UnknownLink("b.nothing".parse().unwrap())),
    ];
    assert_eq!(errors, expected);
}

#[test]
fn ports_must_have_the_same_type() {
    let read = |link: &str| {
        plan(&pipeline(
            json!({
                "count": { "kind": "count" },
                "ids": { "kind": "ids" },
                "z": { "kind": "filter", "inputs": { "source": link } },
            }),
            "z.color",
        ))
        .unwrap_err()
    };
    for link in ["count.buffer", "ids.color"] {
        let wrong = Problem::WrongType {
            input: "source".into(),
            output: link.into(),
        };
        assert!(read(link).contains(&(Some("z".into()), wrong)), "{link}");
    }
}

#[test]
fn a_depth_texture_cannot_be_shown() {
    let result = plan(&pipeline(
        json!({ "scene": { "kind": "draw" } }),
        "scene.depth",
    ));
    assert_eq!(result.unwrap_err(), [(None, Problem::WrongFinalOutput)]);
}

#[test]
fn a_texture_of_integers_cannot_be_shown() {
    for kind in ["ids", "signed"] {
        let result = plan(&pipeline(json!({ "a": { "kind": kind } }), "a.color"));
        let expected = [(None, Problem::WrongFinalOutput)];
        assert_eq!(result.unwrap_err(), expected, "{kind}");
    }
}

#[test]
fn a_texture_too_large_for_the_gpu_is_refused() {
    let result = plan(&pipeline(
        json!({ "huge": { "kind": "huge" } }),
        "huge.color",
    ));
    let expected = Problem::TextureTooLarge {
        output: "color".into(),
        width: 100_000,
        height: 1,
        max: Limits::default().max_texture_dimension_2d,
    };
    assert_eq!(result.unwrap_err(), on("huge", expected));
}

#[test]
fn what_the_gpu_lacks_is_named() {
    let capabilities = Capabilities::default();
    assert_eq!(capabilities.missing(&describe("draw")), None);
    let missing = capabilities.missing(&describe("rays"));
    assert!(matches!(missing, Some(Problem::Unsupported(what)) if what.contains("RAY_QUERY")));

    let mut greedy = describe("draw");
    greedy.limits = Some(Limits {
        max_bind_groups: 1000,
        ..Limits::default()
    });
    let missing = capabilities.missing(&greedy);
    assert!(
        matches!(missing, Some(Problem::Unsupported(what)) if what.contains("max_bind_groups"))
    );
}

#[test]
fn textures_get_the_usages_their_passes_need() {
    let plan = plan(&pipeline(
        json!({ "scene": { "kind": "draw" } }),
        "scene.color",
    ))
    .unwrap();
    let needed = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    assert!(plan.textures.iter().all(|slot| slot.usage.contains(needed)));
}

/// Builds random pipelines and checks what must always hold for a plan.
#[test]
fn random_pipelines_give_valid_plans() {
    let mut seed = 1_u32;
    let mut random = |max: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % max
    };
    let mut compiled = 0;
    for _ in 0..2_000 {
        let count = 2 + random(10);
        let mut nodes = serde_json::Map::new();
        nodes.insert("n0".into(), json!({ "kind": "draw" }));
        for index in 1..count {
            let previous = if random(5) == 0 { "@previous" } else { "" };
            let mut node = match random(3) {
                0 => json!({ "kind": "overlay", "inputs": {
                    "target": format!("n{}.color", random(index))
                } }),
                1 => json!({ "kind": "mix", "inputs": {
                    "a": format!("n{}.color", random(index)),
                    "b": format!("n{}.color{previous}", random(count))
                } }),
                _ => json!({
                    "kind": "filter",
                    "inputs": { "source": format!("n{}.color", random(index)) },
                    "repeat": { "times": 1 + random(3), "output": "color", "input": "source" }
                }),
            };
            if random(4) == 0 {
                let input = node["inputs"].as_object().unwrap().keys().next().cloned();
                node["when"] = json!("on");
                node["bypass"] = json!({ "color": input });
            }
            nodes.insert(format!("n{index}"), node);
        }
        let output = format!("n{}.color", count - 1);
        let on = json!({ "on": random(2) == 0 });
        if let Ok(plan) = plan(&pipeline_with(on, nodes.into(), &output)) {
            compiled += 1;
            check_contents(&plan);
        }
    }
    assert!(compiled > 400, "only {compiled} pipelines were valid");
}

/// Replays a plan while remembering which pass last wrote each slot, and checks
/// that every read finds the content it expects.
///
/// # Arguments
///
/// * `plan` - Plan to look at.
fn check_contents(plan: &Plan) {
    let mut slots: BTreeMap<usize, usize> = BTreeMap::new();
    let mut written = vec![false; plan.resources.len()];
    for step in &plan.steps {
        for (_, access) in step.inputs.iter().filter(|(_, access)| !access.previous) {
            assert!(written[access.resource], "read before it is written");
            if let Slot::Shared(slot) = plan.resources[access.resource].slot {
                assert_eq!(slots[&slot], access.resource, "overwritten too early");
            }
        }
        for (_, access) in &step.outputs {
            written[access.resource] = true;
            if let Slot::Shared(slot) = plan.resources[access.resource].slot {
                slots.insert(slot, access.resource);
            }
        }
    }
    if let Slot::Shared(slot) = plan.resources[plan.output.resource].slot {
        assert_eq!(
            slots[&slot], plan.output.resource,
            "the final image is overwritten"
        );
    }
}
