use network_script_types::{
    Block, BlockKind, Call, Edit, ExpressionKind, Path, Script, message_text,
};
use network_types::Moment;

const EXAMPLE: &str = include_str!("../../../../assets/network/move.lua");

/// A script that must be right.
///
/// # Arguments
///
/// * `text` - Its text.
fn parse(text: &str) -> Script {
    Script::parse(text).unwrap()
}

/// Checks what a change writes.
///
/// # Arguments
///
/// * `before` - The script.
/// * `edit` - The change.
/// * `after` - What the script must be then.
#[track_caller]
fn check(before: &str, edit: Edit, after: &str) {
    let script = parse(before).edit(&edit).unwrap();
    assert_eq!(script.text(), after);
}

/// Whether a block, or one inside, is something that blocks do not know.
///
/// # Arguments
///
/// * `block` - The block.
fn is_code(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Code) || block.bodies().any(|it| it.blocks.iter().any(is_code))
}

#[test]
fn the_example_is_only_made_of_blocks() {
    let script = parse(EXAMPLE);
    assert_eq!(script.text(), EXAMPLE);
    let codes = script.body().blocks.iter().filter(|block| is_code(block));
    let codes: Vec<_> = codes.map(|block| script.part(&block.span)).collect();
    assert_eq!(codes, Vec::<&str>::new());
    let names: Vec<_> = script.messages().map(|message| &*message.name).collect();
    assert_eq!(names, ["move", "place"]);
    assert_eq!(
        script.variables().collect::<Vec<_>>(),
        ["speed", "wishes", "places"]
    );
}

#[test]
fn a_message_is_written_as_it_is_read() {
    let script = parse(EXAMPLE);
    for block in &script.body().blocks {
        if let BlockKind::Message(message) = &block.kind {
            assert_eq!(message_text(message), script.part(&block.span));
        }
    }
    let text = "message(\"a\", { fields = { { \"x\", \"fixed\", min = -2.5, bits = 3 } } })";
    let script = parse(text);
    let message = script.messages().next().unwrap();
    let again = parse(&message_text(message));
    assert_eq!(again.messages().next().unwrap(), message);
}

#[test]
fn what_is_not_simple_stays_code() {
    for text in [
        "message(\"a\", options)",
        "message(\"a\", { -- why\n})",
        "a.b()",
        "local a, b = 1, 2",
        "while x do end",
        "local function f() end",
        "on_tick(\"client\", f)",
        "return",
    ] {
        let script = parse(text);
        assert_eq!(script.body().blocks[0].kind, BlockKind::Code, "{text}");
    }
}

#[test]
fn values_have_their_kind() {
    let script = parse("log({ a = -1, b = (x + 1) * axis(\"A\", \"D\"), c = true, d = x.y })");
    let BlockKind::Call(call) = &script.body().blocks[0].kind else {
        panic!("it is a call");
    };
    let ExpressionKind::Table(fields) = &call.arguments[0].kind else {
        panic!("it is a table");
    };
    assert_eq!(fields[0].1.kind, ExpressionKind::Number(-1.0));
    let ExpressionKind::Operation {
        left,
        operator,
        right,
    } = &fields[1].1.kind
    else {
        panic!("it is an operation");
    };
    assert!(matches!(left.kind, ExpressionKind::Group(_)));
    assert_eq!(script.part(operator), "*");
    assert!(matches!(right.kind, ExpressionKind::Call(_)));
    assert_eq!(fields[2].1.kind, ExpressionKind::Bool(true));
    assert_eq!(fields[3].1.kind, ExpressionKind::Code);
}

#[test]
fn a_value_goes_to_its_last_sign() {
    let script = parse("wishes[player] = places[values.object]");
    let BlockKind::Assign { name, value } = &script.body().blocks[0].kind else {
        panic!("it changes a variable");
    };
    assert_eq!(script.part(name), "wishes[player]");
    assert_eq!(script.part(&value.span), "places[values.object]");
}

#[test]
fn an_error_tells_its_line() {
    let error = Script::parse("local a = 1\nlocal b = =\n").unwrap_err();
    assert!(error.to_string().starts_with("2: "), "{error}");
}

const SMALL: &str = "\
-- Top.

-- First.
log(1)
log(2) -- two

on_tick(\"client\", function()
    if a then
        log(3)
    else
    end
end)
";

fn tick() -> Path {
    Path::top(2)
}

#[test]
fn blocks_are_added_where_asked() {
    let new = |place| Edit::Insert(place, "log(0)".to_owned());
    check(
        SMALL,
        new(Path::top(2)),
        &SMALL.replace("-- two\n", "-- two\nlog(0)\n"),
    );
    check(
        SMALL,
        new(Path::top(3)),
        &format!("{SMALL}log(0)\n").replace("end)\nlog(0)\n", "end)\nlog(0)\n"),
    );
    let condition = tick().inside(0, 0);
    let first = SMALL.replace("then\n", "then\n        log(0)\n");
    check(SMALL, new(condition.inside(0, 0)), &first);
    let last = SMALL.replace("log(3)\n", "log(3)\n        log(0)\n");
    check(SMALL, new(condition.inside(0, 1)), &last);
    let other = SMALL.replace("else\n", "else\n        log(0)\n");
    check(SMALL, new(condition.inside(1, 0)), &other);
    check("", new(Path::top(0)), "log(0)\n");
    check("-- Nothing", new(Path::top(0)), "-- Nothing\nlog(0)\n");
    check("a()", new(Path::top(1)), "a()\nlog(0)");
    check("a()", new(Path::top(0)), "log(0)\na()");
    check("a() b()", new(Path::top(1)), "a()\nlog(0)\n b()");
    let inline = "on_join(function() end)";
    check(
        inline,
        new(Path::top(0).inside(0, 0)),
        "on_join(function()\n    log(0)\n end)",
    );
}

#[test]
fn a_block_goes_away_with_its_comments() {
    check(
        SMALL,
        Edit::Remove(Path::top(0)),
        &SMALL.replace("-- First.\nlog(1)\n", ""),
    );
    check("a() b() c()", Edit::Remove(Path::top(1)), "a()  c()");
    let branch = tick().inside(0, 0).inside(0, 0);
    check(
        SMALL,
        Edit::Remove(branch),
        &SMALL.replace("        log(3)\n", ""),
    );
}

/// It cannot move in itself.
#[test]
fn a_block_moves_with_what_it_holds() {
    let condition = tick().inside(0, 0);
    let moved = SMALL.replace("-- First.\nlog(1)\n", "");
    let into = moved.replace("log(3)\n", "log(3)\n        -- First.\n        log(1)\n");
    check(
        SMALL,
        Edit::Move(Path::top(0), condition.inside(0, 1)),
        &into,
    );

    let out = "\
-- Top.

if a then
    log(3)
else
end
-- First.
log(1)
log(2) -- two

on_tick(\"client\", function()
end)
";
    check(SMALL, Edit::Move(condition.clone(), Path::top(0)), out);
    check(
        SMALL,
        Edit::Move(condition.clone(), condition.inside(0, 0)),
        SMALL,
    );
    check(
        SMALL,
        Edit::Move(condition.clone(), condition.after(1)),
        SMALL,
    );
}

#[test]
fn an_operation_keeps_its_values() {
    let sign = |text: &str, sign: &str| {
        let at = text.find(sign).unwrap();
        at..at + sign.len()
    };
    for (before, old, new, after) in [
        ("log(a * b + c)", "*", "==", "log((a == b) + c)"),
        ("log(a + b * c)", "+", "*", "log(a * (b * c))"),
        ("log(a * b + c)", "*", "/", "log(a / b + c)"),
        ("log(a .. b .. c)", "..", "==", "log(a == b .. c)"),
        ("log((a + b) * c)", "+", "-", "log((a - b) * c)"),
        ("log(a*b)", "*", "+", "log(a+b)"),
        ("log(a*b)", "*", "and", "log(a and b)"),
        ("log(1*2)", "*", "..", "log(1 .. 2)"),
        ("log(a+-2)", "+", "-", "log(a- -2)"),
        ("log(a*b+c)", "*", "or", "log((a or b)+c)"),
        ("log(a+b*c)", "+", "^", "log(a^(b*c))"),
    ] {
        check(
            before,
            Edit::Operator(sign(before, old), new.to_owned()),
            after,
        );
    }
    for (before, old, new, after) in [
        ("log(x * y)", "y", "a or b", "log(x * (a or b))"),
        ("log(x * y)", "y", "(a) + (b)", "log(x * ((a) + (b)))"),
        ("log(x * y)", "y", "(a + b)", "log(x * (a + b))"),
        ("log(x * y)", "y", "-2", "log(x * -2)"),
        ("log(x)", "x", "a or b", "log(a or b)"),
        ("log(a-x)", "x", "-2", "log(a- -2)"),
        ("log(x^2)", "x", "-2", "log((-2)^2)"),
        ("log(x^2)", "x", "-a", "log((-a)^2)"),
        ("log(2^x)", "x", "-2", "log(2^-2)"),
        ("log((x)and(b))", "(x)", "x", "log(x and(b))"),
        ("log(x..b)", "x", "5", "log(5 ..b)"),
        ("log(x*2)", "x", "a+b", "log((a+b)*2)"),
    ] {
        check(
            before,
            Edit::Value(sign(before, old), new.to_owned()),
            after,
        );
    }
}

#[test]
fn comments_stay_with_what_they_are_about() {
    let license = "-- License\nlog(1)\nlog(2) -- two\nlog(3)\n";
    let block = Path::top;
    check(
        license,
        Edit::Remove(block(0)),
        "-- License\nlog(2) -- two\nlog(3)\n",
    );
    check(
        license,
        Edit::Move(block(1), block(0)),
        "-- License\nlog(2) -- two\nlog(1)\nlog(3)\n",
    );
    for text in [
        "message(\"a\", -- why\n{ from = \"client\" })",
        "message( -- why\n\"a\", { from = \"client\" })",
    ] {
        assert!(is_code(&parse(text).body().blocks[0]), "{text}");
    }
    let script = parse("message(\"--\", { from = \"client\" })");
    assert_eq!(script.messages().count(), 1);
}

/// A copy of a block that is in another one starts at the margin.
#[test]
fn a_file_keeps_its_own_layout() {
    let insert = |place| Edit::Insert(place, "log(9)".to_owned());
    let inside = Path::top(0).inside(0, 1);
    let windows = "if a then\r\n    log(1)\r\nend\r\nlog(2)\r\n";
    check(
        windows,
        insert(inside.clone()),
        "if a then\r\n    log(1)\r\n    log(9)\r\nend\r\nlog(2)\r\n",
    );
    let tabs = "if a then\n\tif b then\n\tend\nend\n";
    check(
        tabs,
        insert(Path::top(0).inside(0, 0).inside(0, 0)),
        "if a then\n\tif b then\n\t\tlog(9)\n\tend\nend\n",
    );
    check("log(1); log(2)\n", Edit::Remove(Path::top(0)), "log(2)\n");
    let script = parse("if a then\n    if b then\n        log(1)\n    end\nend");
    let block = script.block(&Path::top(0).inside(0, 0)).unwrap();
    assert_eq!(script.copy_of(block), "if b then\n    log(1)\nend");
}

/// The last two changes are right alone, but `-2^b` is `-(2^b)`.
#[test]
fn several_changes_can_come_at_once() {
    let script = parse("rate(30)\nlog(1)\n");
    let edits = [
        Edit::Insert(Path::top(1), "log(0)".to_owned()),
        Edit::Value(5..7, "60".to_owned()),
        Edit::Value(13..14, "2".to_owned()),
        Edit::Replace(9..15, "lost".to_owned()),
    ];
    let changed = script.edit_all(&edits).unwrap();
    assert_eq!(changed.text(), "rate(60)\nlog(0)\nlog(2)\n");

    let script = parse("log(a*b)");
    let edits = [
        Edit::Value(4..5, "-2".to_owned()),
        Edit::Operator(5..6, "^".to_owned()),
    ];
    assert!(script.edit_all(&edits).is_err());
}

#[test]
fn a_change_that_is_not_lua_is_refused() {
    let script = parse("log(1)");
    for text in ["", "1 +", ") log(", "end", "1, 2", "1 -- one", "1;", "1)(2"] {
        let edit = Edit::Value(4..5, text.to_owned());
        assert!(script.edit(&edit).is_err(), "{text}");
    }
    assert!(script.edit(&Edit::Replace(4..5, "1 +".to_owned())).is_err());
    let edit = Edit::Value(4..5, "a.b".to_owned());
    assert_eq!(script.edit(&edit).unwrap().text(), "log(a.b)");
    assert!(script.edit(&Edit::Remove(Path::top(9))).is_err());
}

#[test]
fn a_message_changes_its_name_everywhere() {
    let script = parse(EXAMPLE);
    let argument = |call: &Call| (call.function == "send").then_some(0);
    let uses = script.uses_of_message("place", argument);
    let parts = uses.into_iter().map(|it| (it, "\"spot\"".to_owned()));
    let new = script.edit(&Edit::Several(parts.collect())).unwrap();
    assert_eq!(
        new.text(),
        EXAMPLE
            .replace("send(\"place\"", "send(\"spot\"")
            .replace("receive(\"place\"", "receive(\"spot\"")
    );
}

#[test]
fn a_message_is_found_in_what_blocks_show_as_code() {
    let argument = |call: &Call| (call.function == "send").then_some(0);
    for text in [
        "local function push() send(\"hit\", {}) end",
        "while false do send(\"hit\", {}) end",
        "repeat send(\"hit\", {}) until true",
        "wait(function() send(\"hit\", {}) end)",
        "tools.run(send(\"hit\", {}))",
        "on_receive(\"hit\", take)",
        "log(1 + send(\"hit\", {}))",
    ] {
        let uses = parse(text).uses_of_message("hit", argument);
        let start = text.find("\"hit\"").unwrap();
        let expected = start..start + "\"hit\"".len();
        assert_eq!(uses, [expected], "{text}");
    }
    let others = "message(\"hit\", { fields = {} })\nlog(\"hit\")\nsend(\"miss\", {})";
    assert!(parse(others).uses_of_message("hit", argument).is_empty());
}

#[test]
fn events_know_what_they_give() {
    let script = parse(EXAMPLE);
    let events = script
        .body()
        .blocks
        .iter()
        .filter_map(|block| match &block.kind {
            BlockKind::Event {
                moment, parameters, ..
            } => Some((*moment, parameters.join(" "))),
            _ => None,
        });
    let expected = [
        (Moment::Tick, ""),
        (Moment::Receive, "values player"),
        (Moment::Leave, "player"),
        (Moment::Tick, ""),
        (Moment::Receive, "values"),
        (Moment::Frame, ""),
    ];
    assert!(events.eq(expected.map(|(moment, names)| (moment, names.to_owned()))));
}
