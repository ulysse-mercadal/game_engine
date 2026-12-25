use coding_style::check;

/// What is wrong in some code, one problem per line.
///
/// # Arguments
///
/// * `source` - Content of a Rust file.
fn problems(source: &str) -> String {
    let problems = check(source).unwrap();
    let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

#[test]
fn a_documented_function_is_accepted() {
    let source = r"
        /// Moves an object.
        ///
        /// # Arguments
        ///
        /// * `object` - What to move.
        /// * `offset` - How far, in meters.
        ///
        /// # Errors
        ///
        /// Fails if the object is locked.
        pub fn translate(object: &mut Object, offset: Vec3) -> Result<(), Locked> {
            object.translate(offset)
        }
    ";
    assert_eq!(problems(source), "");
}

#[test]
fn comments_are_refused_in_and_out_of_functions() {
    let source = "// Outside.\nfn draw() {\n    let a = 1; // Inside.\n    /* A block. */\n}\n";
    let lines: Vec<_> = check(source).unwrap().iter().map(|one| one.line).collect();
    assert_eq!(lines, [1, 3, 4]);
}

#[test]
fn a_comment_after_the_one_about_safety_is_refused() {
    let source = "fn read() {\n// SAFETY: it is there.\n\n// Another one.\nunsafe {}\n}";
    let lines: Vec<_> = check(source).unwrap().iter().map(|one| one.line).collect();
    assert_eq!(lines, [4]);
}

#[test]
fn texts_and_safety_comments_are_not_refused() {
    let source = r#"
        fn read() -> u8 {
            let link = "https://example.com";
            // SAFETY: the pointer comes from a reference, which
            // is still there.
            unsafe { *link.as_ptr() }
        }
    "#;
    assert_eq!(problems(source), "");
}

#[test]
fn each_argument_has_to_be_described() {
    let source = "
        /// Adds two numbers.
        ///
        /// # Arguments
        ///
        /// * `left` - The first one.
        /// * `right` -
        fn add(left: u32, right: u32) {}
    ";
    let expected = "8: `add` does not describe `right` in `# Arguments`";
    assert_eq!(problems(source), expected);
}

#[test]
fn arguments_that_are_gone_or_moved_are_found() {
    let source = "
        /// Shows a number.
        ///
        /// # Arguments
        ///
        /// * `value` - The number.
        /// * `unit` - Written after it.
        fn show(value: f64) {}

        /// Hides a number.
        ///
        /// # Arguments
        ///
        /// * `value` - The number.
        /// * `unit` - Written after it.
        fn hide(unit: &str, value: f64) {}
    ";
    let expected = "8: `show` describes `unit`, which it does not take\n\
                    16: `hide` describes its arguments in another order";
    assert_eq!(problems(source), expected);
}

#[test]
fn arguments_taken_apart_and_unused_ones_have_a_name() {
    let source = "
        /// Turns the wheels.
        ///
        /// # Arguments
        ///
        /// * `time` - Time since the last frame.
        /// * `speed` - Not used yet.
        fn turn(Read(time): Read<Time>, _speed: f32) {}
    ";
    assert_eq!(problems(source), "");
}

#[test]
fn a_public_function_says_what_it_does_and_how_it_fails() {
    let source = "pub fn save() -> io::Result<()> { Ok(()) }";
    let expected = "1: `save` needs a section `# Errors`\n\
                    1: `save` says nothing about what it does";
    assert_eq!(problems(source), expected);
    assert_eq!(problems("fn save() -> io::Result<()> { Ok(()) }"), "");
}

#[test]
fn a_trait_is_documented_once() {
    let source = "
        trait Shape {
            fn scale(&mut self, factor: f32);
        }
        impl Shape for Circle {
            fn scale(&mut self, factor: f32) {}
        }
    ";
    let expected = "3: `scale` does not describe `factor` in `# Arguments`\n\
                    3: `scale` says nothing about what it does";
    assert_eq!(problems(source), expected);
}

#[test]
fn four_levels_are_too_deep() {
    let source = "
        fn search() {
            for a in b {
                if a {
                    match c {
                        _ => while d {},
                    }
                }
            }
        }
    ";
    let expected = "6: `search` has more than 3 conditions and loops inside each other";
    assert_eq!(problems(source), expected);
}

#[test]
fn a_chain_of_conditions_is_not_deep() {
    let source = "
        fn choose() {
            if a {
            } else if b {
            } else if c {
            } else if d {
            } else if e {
            }
        }
    ";
    assert_eq!(problems(source), "");
}

#[test]
fn safety_is_only_explained_in_front_of_unsafe_code() {
    let source = "fn read() {\n// SAFETY: nothing to fear.\nlet a = 1;\nunsafe {}\n}";
    assert!(problems(source).starts_with("2: comment in the code"));
}

#[test]
fn sections_alone_do_not_say_what_a_function_does() {
    let source = "
        /// # Arguments
        ///
        /// * `offset` - How far.
        fn translate(offset: f32) {}
    ";
    let expected = "5: `translate` says nothing about what it does";
    assert_eq!(problems(source), expected);
}

#[test]
fn a_hidden_line_of_an_example_is_not_a_title() {
    let source = "
        /// Moves.
        ///
        /// # Arguments
        ///
        /// ```
        /// # let hidden = 1;
        /// ```
        /// * `type` - What to move.
        fn translate(r#type: Kind) {}
    ";
    assert_eq!(problems(source), "");
}

#[test]
fn a_private_trait_only_documents_arguments() {
    assert_eq!(problems("trait Named { fn name(&self); }"), "");
    assert_ne!(problems("pub trait Named { fn name(&self); }"), "");
}

#[test]
fn a_type_named_result_is_not_a_failure() {
    let source = "/// What is under the mouse.\npub fn hit() -> HitResult {}";
    assert_eq!(problems(source), "");
}

#[test]
fn what_a_loop_goes_through_is_outside_of_it() {
    let source = "fn f() { if a { if b { for x in match c { _ => d } {} } } }";
    assert_eq!(problems(source), "");
}
