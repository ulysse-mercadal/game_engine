use render_api::{Link, Pipeline, PipelineError, Value, ValueType};

const TEXT: &str = r#"{
  "version": 1,
  "parameters": {
    "bloom": true,
    "exposure": 1.5,
    "tint": [
      1.0,
      0.5,
      0.25
    ]
  },
  "nodes": {
    "bloom": {
      "kind": "shader.fullscreen",
      "settings": {
        "shader": "bloom.wgsl"
      },
      "fallbacks": [
        {
          "kind": "shader.simple"
        }
      ],
      "inputs": {
        "history": "bloom.color@previous",
        "source": "scene.color"
      },
      "values": {
        "exposure": {
          "parameter": "exposure"
        },
        "radius": 4.0
      },
      "when": "bloom",
      "bypass": {
        "color": "source"
      },
      "repeat": {
        "times": 4,
        "output": "color",
        "input": "source"
      }
    },
    "scene": {
      "kind": "scene.opaque"
    }
  },
  "output": "bloom.color"
}
"#;

#[test]
fn a_pipeline_survives_being_saved() {
    let pipeline = Pipeline::from_text(TEXT).unwrap();
    assert_eq!(pipeline.to_text().unwrap(), TEXT);
}

#[test]
fn a_file_from_a_newer_engine_is_refused_by_its_version() {
    let error = Pipeline::from_text(r#"{ "version": 9, "passes": [] }"#);
    assert!(matches!(error, Err(PipelineError::Version(9))));
}

#[test]
fn a_misspelled_field_is_refused() {
    let text = TEXT.replace("\"when\"", "\"wen\"");
    let error = Pipeline::from_text(&text).unwrap_err().to_string();
    assert!(error.contains("wen"), "{error}");
}

#[test]
fn a_misspelled_field_of_a_value_is_refused() {
    let parameter = "\"parameter\": \"exposure\"";
    let text = TEXT.replace(parameter, &format!("{parameter}, \"scale\": 2.0"));
    assert_ne!(text, TEXT);
    assert!(Pipeline::from_text(&text).is_err());
}

#[test]
fn the_same_name_cannot_be_used_twice() {
    let shader = "\"shader\": \"bloom.wgsl\"";
    for (name, text) in [
        ("bloom", TEXT.replace("\"scene\": {", "\"bloom\": {")),
        (
            "shader",
            TEXT.replace(shader, &format!("{shader}, {shader}")),
        ),
    ] {
        let error = Pipeline::from_text(&text).unwrap_err().to_string();
        assert!(
            error.contains(&format!("`{name}` is there twice")),
            "{error}"
        );
    }
}

#[test]
fn names_cannot_contain_the_separators_of_links() {
    let text = TEXT.replace("\"scene\": {", "\"my.scene\": {");
    let error = Pipeline::from_text(&text);
    assert!(matches!(error, Err(PipelineError::NodeName(name)) if name == "my.scene"));
}

#[test]
fn links_are_written_as_text() {
    let link: Link = "blur.color@previous".parse().unwrap();
    assert!(link.previous);
    assert_eq!(
        (link.node.as_str(), link.output.as_str()),
        ("blur", "color")
    );
    assert_eq!(link.to_string(), "blur.color@previous");
    for wrong in ["", "blur", "blur.", ".color", "a.b.c", "a.b@next"] {
        assert!(wrong.parse::<Link>().is_err(), "{wrong}");
    }
}

#[test]
fn a_value_must_fit_its_type() {
    let accepted = [
        (ValueType::Bool, Value::Bool(true)),
        (ValueType::Int, Value::Number(-3.0)),
        (ValueType::Uint, Value::Number(4_294_967_295.0)),
        (ValueType::Float, Value::Number(0.5)),
        (ValueType::Vec3, Value::Vector(vec![0.0; 3])),
    ];
    let refused = [
        (ValueType::Bool, Value::Number(1.0)),
        (ValueType::Int, Value::Number(0.5)),
        (ValueType::Uint, Value::Number(-1.0)),
        (ValueType::Float, Value::Bool(true)),
        (ValueType::Vec3, Value::Vector(vec![0.0; 4])),
    ];
    for (kind, value) in accepted {
        assert!(kind.accepts(&value), "{kind:?} {value:?}");
    }
    for (kind, value) in refused {
        assert!(!kind.accepts(&value), "{kind:?} {value:?}");
    }
}

#[test]
fn an_overlay_reads_the_image_below_and_keeps_its_own_names() {
    let mut pipeline = Pipeline::from_text(
        r#"{ "version": 1, "nodes": { "scene": { "kind": "scene" } }, "output": "scene.color" }"#,
    )
    .unwrap();
    let grid = Pipeline::from_text(
        r#"{
            "version": 1,
            "parameters": { "opacity": 0.5, "is_on": true },
            "nodes": {
                "scene": { "kind": "depth" },
                "grid": {
                    "kind": "grid",
                    "inputs": { "color": "below.color", "depth": "scene.depth" },
                    "values": { "opacity": { "parameter": "opacity" } },
                    "when": "is_on"
                }
            },
            "output": "grid.color"
        }"#,
    )
    .unwrap();
    pipeline.add_overlay("a", &grid).unwrap();
    pipeline.add_overlay("b", &grid).unwrap();
    assert_eq!(pipeline.output, Link::new("b/grid", "color"));
    let node = |name: &str| &pipeline.nodes[name];
    assert_eq!(node("a/grid").inputs["color"], Link::new("scene", "color"));
    assert_eq!(node("b/grid").inputs["color"], Link::new("a/grid", "color"));
    assert_eq!(
        node("b/grid").inputs["depth"],
        Link::new("b/scene", "depth")
    );
    assert_eq!(node("b/grid").when.as_deref(), Some("b/is_on"));
    assert_eq!(pipeline.parameters.len(), 4);
    for link in ["below.depth", "below.color@previous"] {
        let text = grid.to_text().unwrap().replace("below.color", link);
        let wrong = Pipeline::from_text(&text).unwrap();
        let error = pipeline.clone().add_overlay("c", &wrong).unwrap_err();
        assert!(error.to_string().contains(link), "{error}");
    }
    // It can still be saved.
    let text = pipeline.to_text().unwrap();
    assert_eq!(Pipeline::from_text(&text).unwrap(), pipeline);
}
