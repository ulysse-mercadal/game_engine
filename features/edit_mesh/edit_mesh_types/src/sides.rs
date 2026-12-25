/// Ends and starts of names that tell a side, with the ones of the other side.
const SIDES: [[&str; 2]; 6] = [
    ["L", "R"],
    ["l", "r"],
    ["Left", "Right"],
    ["left", "right"],
    ["Gauche", "Droite"],
    ["gauche", "droite"],
];
/// What separates a letter from the rest of the name.
const SEPARATORS: [char; 4] = ['.', '_', '-', ' '];

/// The same name for the other side, such as "Hand.R" for "Hand.L". `None` if the name does not
/// tell a side.
///
/// # Arguments
///
/// * `name` - The one of a bone.
pub fn opposite_side(name: &str) -> Option<String> {
    let pairs = SIDES.into_iter().flat_map(|[a, b]| [[a, b], [b, a]]);
    let mut others = pairs.filter_map(|[side, other]| {
        let is_letter = side.len() == 1;
        let is_apart = |rest: &str, next: Option<char>| {
            !rest.is_empty() && (!is_letter || next.is_some_and(|it| SEPARATORS.contains(&it)))
        };
        let start = name.strip_suffix(side);
        let start = start.filter(|rest| is_apart(rest, rest.chars().next_back()));
        let end = name.strip_prefix(side);
        let end = end.filter(|rest| is_apart(rest, rest.chars().next()));
        let ends = start.map(|rest| format!("{rest}{other}"));
        ends.or_else(|| end.map(|rest| format!("{other}{rest}")))
    });
    others.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_an_opposite() {
        let pairs = [
            ("Hand.L", "Hand.R"),
            ("arm_r", "arm_l"),
            ("L_leg", "R_leg"),
            ("LeftFoot", "RightFoot"),
            ("Bras gauche", "Bras droite"),
        ];
        for (name, other) in pairs {
            assert_eq!(opposite_side(name).as_deref(), Some(other));
            assert_eq!(opposite_side(other).as_deref(), Some(name));
        }
        for name in ["Tail", "L", "spine", "Controller", ""] {
            assert_eq!(opposite_side(name), None, "{name}");
        }
    }
}
