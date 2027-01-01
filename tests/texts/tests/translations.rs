//! Checks that everything that the user reads is in every language.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

type Texts = BTreeMap<String, String>;

/// A crate that shows something to the user.
struct Shown {
    folder: PathBuf,
    /// Its own code.
    sources: Vec<TokenStream>,
    /// The one of the rest of its feature, whose names it can show.
    others: Vec<TokenStream>,
    /// Those of each language.
    files: BTreeMap<PathBuf, Texts>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What is in a folder, sorted. Nothing if there is no such folder.
///
/// # Arguments
///
/// * `folder` - The folder.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    entries
}

fn shown() -> Vec<Shown> {
    let own = ["editor", "contracts/ui_kit", "contracts/editor_api"];
    let mut folders = own.map(|folder| root().join(folder)).to_vec();
    for feature in entries(&root().join("features")) {
        let crates = entries(&feature).into_iter();
        folders.extend(crates.filter(|it| it.to_string_lossy().ends_with("_editor")));
    }
    folders.into_iter().map(Shown::read).collect()
}

/// The crates of the same feature that have no texts themselves.
///
/// # Arguments
///
/// * `folder` - The folder of a crate.
fn others_of(folder: &Path) -> Vec<PathBuf> {
    let feature = folder.parent().filter(|it| {
        let above = it.parent().and_then(Path::file_name);
        above.is_some_and(|name| name == "features")
    });
    let crates = feature.map(entries).unwrap_or_default().into_iter();
    crates
        .filter(|it| !it.to_string_lossy().ends_with("_editor"))
        .collect()
}

impl Shown {
    /// Reads the code and the texts of a crate.
    ///
    /// # Arguments
    ///
    /// * `folder` - The folder of the crate.
    fn read(folder: PathBuf) -> Self {
        let mut sources = Vec::new();
        read_sources(&folder.join("src"), &mut sources);
        let mut others = Vec::new();
        for other in others_of(&folder) {
            read_sources(&other.join("src"), &mut others);
        }
        let files = entries(&folder.join("texts")).into_iter().map(|file| {
            let text = std::fs::read_to_string(&file).unwrap();
            let texts = serde_json::from_str(&text).expect("the file is valid");
            (file, texts)
        });
        Self {
            files: files.collect(),
            sources,
            others,
            folder,
        }
    }

    /// Every text of the code.
    fn literals(&self) -> BTreeSet<String> {
        let mut literals = BTreeSet::new();
        for source in self.sources.iter().chain(&self.others) {
            visit(source, &mut |tokens| {
                literals.extend(tokens.iter().filter_map(text_of));
            });
        }
        literals
    }

    /// The names of the variants in lists such as `[("Center", "At the center")]`, which are
    /// those of the code.
    fn variants(&self) -> BTreeSet<String> {
        let mut variants = BTreeSet::new();
        for source in self.sources.iter().chain(&self.others) {
            visit(source, &mut |tokens| {
                variants.extend((0..tokens.len()).filter_map(|at| variant_at(tokens, at)));
            });
        }
        variants
    }

    /// The lines of a menu that the code puts in order. Another crate can bring them, with their translation.
    fn placed(&self) -> BTreeSet<String> {
        let mut placed = BTreeSet::new();
        for source in &self.sources {
            visit(source, &mut |tokens| {
                placed.extend((0..tokens.len()).filter_map(|at| placed_at(tokens, at)));
            });
        }
        placed
    }

    /// The texts that the code asks to translate.
    fn translated(&self) -> BTreeSet<String> {
        let mut translated = BTreeSet::new();
        for source in &self.sources {
            visit(source, &mut |tokens| {
                translated.extend((0..tokens.len()).filter_map(|at| translated_at(tokens, at)));
            });
        }
        translated
    }
}

/// Reads the code of a folder and of those inside, without the tests. The folder of the
/// assistant is left out: what is said to an AI is always in English.
///
/// # Arguments
///
/// * `folder` - The folder.
/// * `sources` - Where to add the code.
fn read_sources(folder: &Path, sources: &mut Vec<TokenStream>) {
    for path in entries(folder) {
        if path.ends_with("src/assistant") {
            continue;
        }
        if path.is_dir() {
            read_sources(&path, sources);
        } else if path.extension().is_some_and(|it| it == "rs") {
            let code = std::fs::read_to_string(&path).unwrap();
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
            sources.push(code.parse().expect("the code is valid"));
        }
    }
}

/// Calls `see` with the tokens that follow each other at every level.
///
/// # Arguments
///
/// * `tokens` - The code.
/// * `see` - What to do with the tokens of each level.
fn visit(tokens: &TokenStream, see: &mut impl FnMut(&[TokenTree])) {
    let tokens: Vec<_> = tokens.clone().into_iter().collect();
    see(&tokens);
    for token in &tokens {
        if let TokenTree::Group(group) = token {
            visit(&group.stream(), see);
        }
    }
}

/// The text of a token, if it is one.
///
/// # Arguments
///
/// * `token` - The token.
fn text_of(token: &TokenTree) -> Option<String> {
    let TokenTree::Literal(literal) = token else {
        return None;
    };
    let text = syn::parse_str::<syn::LitStr>(&literal.to_string()).ok()?;
    Some(text.value())
}

/// Whether a token is this name.
///
/// # Arguments
///
/// * `token` - The token.
/// * `name` - The name.
fn is_name(token: &TokenTree, name: &str) -> bool {
    matches!(token, TokenTree::Ident(ident) if ident == name)
}

/// The text that a call or a field translates, if one starts there. The second argument
/// of `FieldLook::new` is such a text.
///
/// # Arguments
///
/// * `tokens` - The code.
/// * `at` - The position where it starts.
fn translated_at(tokens: &[TokenTree], at: usize) -> Option<String> {
    let after = |distance: usize| tokens.get(at + distance);
    let argument = |distance: usize, position: usize| match after(distance)? {
        TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis => {
            let tokens: Vec<_> = group.stream().into_iter().collect();
            text_of(tokens.get(position)?)
        }
        _ => None,
    };
    let token = &tokens[at];
    if ["tr", "tr_with", "absent"]
        .iter()
        .any(|it| is_name(token, it))
    {
        return argument(1, 0).filter(|text| !text.is_empty());
    }
    if is_name(token, "label") {
        return text_of(after(2)?).filter(|text| !text.is_empty());
    }
    if is_name(token, "FieldLook") {
        return argument(4, 2);
    }
    None
}

/// Why something cannot be done, if that starts there. The editor translates it when it shows it.
///
/// # Arguments
///
/// * `tokens` - The code.
/// * `at` - The position where it starts.
fn error_at(tokens: &[TokenTree], at: usize) -> Option<String> {
    let is_error = [
        "OperationError",
        "ModifierError",
        "CommandError",
        "VolumeError",
        "VoxelError",
        "QuadError",
    ];
    if !is_error.iter().any(|it| is_name(&tokens[at], it)) || !is_name(tokens.get(at + 3)?, "new") {
        return None;
    }
    let TokenTree::Group(group) = tokens.get(at + 4)? else {
        return None;
    };
    text_of(&group.stream().into_iter().next()?)
}

/// Why something cannot be done, for all that the features have.
fn errors() -> BTreeSet<String> {
    let mut sources = Vec::new();
    for folder in entries(&root().join("features"))
        .iter()
        .flat_map(|it| entries(it))
    {
        read_sources(&folder.join("src"), &mut sources);
    }
    let mut errors = BTreeSet::new();
    for source in &sources {
        visit(source, &mut |tokens| {
            errors.extend((0..tokens.len()).filter_map(|at| error_at(tokens, at)));
        });
    }
    errors
}

/// The first of two texts in parentheses, unless they are for a function.
///
/// # Arguments
///
/// * `tokens` - The code.
/// * `at` - The position of the parentheses.
fn variant_at(tokens: &[TokenTree], at: usize) -> Option<String> {
    let is_call = at > 0 && !matches!(tokens[at - 1], TokenTree::Punct(_));
    let TokenTree::Group(group) = &tokens[at] else {
        return None;
    };
    if is_call || group.delimiter() != Delimiter::Parenthesis {
        return None;
    }
    let inside: Vec<_> = group.stream().into_iter().collect();
    match &inside[..] {
        [name, _, label] | [name, _, label, _] => text_of(label).and(text_of(name)),
        _ => None,
    }
}

/// The name of a line in the order of a menu, such as `Line("Extrude")` or `In(menu, "Extrude")`.
///
/// # Arguments
///
/// * `tokens` - The code.
/// * `at` - The position where it starts.
fn placed_at(tokens: &[TokenTree], at: usize) -> Option<String> {
    if !["Line", "In"].iter().any(|it| is_name(&tokens[at], it)) {
        return None;
    }
    let TokenTree::Group(group) = tokens.get(at + 1)? else {
        return None;
    };
    text_of(&group.stream().into_iter().last()?)
}

/// Names, which are the same in every language, and what is not for the user: code, the name
/// that egui gives to a key, what is said to an AI, and the names of objects and materials
/// without one, that are saved in files.
const NOT_TRANSLATED: [&str; 11] = [
    "English",
    "Français",
    "Figtree",
    "Inter",
    "JetBrains Mono",
    "Some",
    "Delete",
    "Part {}",
    "Untitled",
    "Option::is_none",
    "New problems in the editor:\n{}",
];

/// Whether a text of the code is for the user, from how it is written.
///
/// # Arguments
///
/// * `text` - The text.
fn is_for_users(text: &str) -> bool {
    let mut letters = text.chars();
    let starts = letters.next().is_some_and(char::is_uppercase);
    let goes_on = letters.next().is_some_and(char::is_lowercase);
    let is_of_the_code = !text.contains(' ') && text.chars().skip(1).any(char::is_uppercase);
    let is_known = is_of_the_code || NOT_TRANSLATED.contains(&text);
    starts && goes_on && !text.contains(['/', '+']) && !is_known
}

const FRENCH_WORDS: [&str; 16] = [
    "attend", "aucun", "aucune", "avec", "dans", "des", "du", "est", "fichier", "fichiers", "IA",
    "la", "le", "les", "objet", "objets",
];

/// Whether a text looks like French.
///
/// # Arguments
///
/// * `text` - The text.
fn is_french(text: &str) -> bool {
    let mut words = text.split(|letter: char| !letter.is_alphabetic());
    text != "Français"
        && (text.contains(['é', 'è', 'à', 'ê', 'ç', '«'])
            || words.any(|word| FRENCH_WORDS.contains(&word)))
}

/// The names between braces.
///
/// # Arguments
///
/// * `text` - The text.
fn values(text: &str) -> BTreeSet<&str> {
    let parts = text.split('{').skip(1);
    parts
        .filter_map(|part| Some(part.split_once('}')?.0))
        .collect()
}

#[test]
fn every_text_is_translated() {
    for shown in shown() {
        let folder = shown.folder.display();
        assert!(!shown.files.is_empty(), "{folder} has no text");
        for (file, texts) in &shown.files {
            let literals = shown.literals().into_iter();
            let mut others = shown.variants();
            others.extend(shown.placed());
            let literals = literals.filter(|text| !others.contains(text));
            let mut needed = shown.translated();
            needed.extend(literals.filter(|text| is_for_users(text)));
            let missing = needed.into_iter();
            let missing: Vec<_> = missing.filter(|text| !texts.contains_key(text)).collect();
            assert!(missing.is_empty(), "{} misses {missing:#?}", file.display());
        }
    }
}

/// What fails has no texts itself: they are in a crate that shows it. The lines of a menu are in the one that brings
/// them.
#[test]
fn every_error_and_every_line_of_a_menu_is_translated() {
    let mut errors = errors();
    let shown = shown();
    assert!(!errors.is_empty());
    errors.extend(shown.iter().flat_map(Shown::placed));
    let mut languages: BTreeMap<_, BTreeSet<&String>> = BTreeMap::new();
    for (file, texts) in shown.iter().flat_map(|it| &it.files) {
        let language = languages.entry(file.file_name().unwrap()).or_default();
        language.extend(texts.keys());
    }
    for (language, texts) in languages {
        let missing: Vec<_> = errors.iter().filter(|it| !texts.contains(it)).collect();
        assert!(
            missing.is_empty(),
            "{} misses {missing:#?}",
            language.display()
        );
    }
}

#[test]
fn no_translation_is_left_behind() {
    let errors = errors();
    for shown in shown() {
        let mut literals = shown.literals();
        literals.extend(errors.iter().cloned());
        for (file, texts) in &shown.files {
            let unused: Vec<_> = texts.keys().filter(|it| !literals.contains(*it)).collect();
            assert!(unused.is_empty(), "{}: {unused:#?}", file.display());
        }
    }
}

#[test]
fn a_translation_keeps_the_values() {
    for (file, texts) in shown().iter().flat_map(|it| &it.files) {
        for (english, text) in texts {
            assert_eq!(values(english), values(text), "{}", file.display());
        }
    }
}

/// They are put together, so one would hide the other.
#[test]
fn crates_agree_on_a_text() {
    let mut known: BTreeMap<_, String> = BTreeMap::new();
    for (file, texts) in shown().iter().flat_map(|it| &it.files) {
        let language = file.file_name().unwrap().to_owned();
        for (english, text) in texts {
            let key = (language.clone(), english.clone());
            let other = known.entry(key).or_insert_with(|| text.clone());
            assert_eq!(other, text, "{}: {english}", file.display());
        }
    }
}

#[test]
fn the_code_is_in_english() {
    for shown in shown() {
        let french = shown.literals().into_iter();
        let french: Vec<_> = french.filter(|text| is_french(text)).collect();
        assert!(french.is_empty(), "{}: {french:#?}", shown.folder.display());
    }
}
