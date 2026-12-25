//! Lets an AI find the actions of plugins, read about them and run them.

use super::values::{check_settings, describe_settings, inside_option, plain};
use super::{Outcome, Step};
use crate::Editor;
use crate::action_run::{ActionRun, Owner, Progress, RunStep};
use crate::actions::ActionResult;
use ai_link::{ActionCall, ActionName};
use bevy_reflect::TypeInfo;
use editor_api::egui::Context;
use editor_api::ui_kit::tr;
use editor_api::{ActionInput, ActionKind, ActionSettings, RegisteredAction, WorldView};
use engine_api::ecs::{ComponentDescriptor, Entity, Value};
use serde_json::{Map, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// How many actions a search gives.
const MOST_FOUND: usize = 12;
/// Words that are shorter say nothing, such as "a" and "of".
const SHORTEST_WORD: usize = 3;
/// What a word that is in the name of an action counts for, and one that only starts the same.
const IN_NAME: u32 = 6;
const LIKE_NAME: u32 = 4;
/// The same in its description.
const IN_ABOUT: u32 = 2;
const LIKE_ABOUT: u32 = 1;

/// A line of the catalog: an action, or one of its kinds.
struct Entry {
    id: &'static str,
    kind: Option<&'static str>,
    label: &'static str,
    about: String,
}

impl Editor {
    /// The actions that do something like this, the closest first. A word that few of them have counts
    /// more than one that is everywhere.
    ///
    /// # Arguments
    ///
    /// * `words` - What to look for, or everything.
    pub(super) fn search_actions(&mut self, words: Option<&str>) -> String {
        let entries = self.catalog();
        let wanted = words_of(words.unwrap_or_default());
        if wanted.is_empty() {
            return overview(&entries);
        }
        let mut scores = vec![0; entries.len()];
        for word in &wanted {
            let of_word: Vec<_> = entries.iter().map(|entry| entry.score(word)).collect();
            let users = of_word.iter().filter(|score| **score > 0).count();
            let rarity = 1 + (entries.len() / users.max(1)).max(1).ilog2();
            let of_word = of_word.into_iter().map(|score| score * rarity);
            scores
                .iter_mut()
                .zip(of_word)
                .for_each(|(sum, it)| *sum += it);
        }
        let scored = scores.into_iter().zip(&entries);
        let mut found: Vec<_> = scored.filter(|(score, _)| *score > 0).collect();
        found.sort_by_key(|(score, entry)| {
            let is_kind = entry.kind.is_some();
            (
                std::cmp::Reverse(*score),
                is_kind,
                entry.label.len(),
                entry.id,
                entry.kind,
            )
        });
        let count = found.len();
        found.truncate(MOST_FOUND);
        let mut text = String::new();
        for (_, entry) in found {
            text += &self.line(entry);
        }
        if count > MOST_FOUND {
            text += &format!("and {} others, less close\n", count - MOST_FOUND);
        }
        super::some_or(text, "nothing, try other words, or none to list everything")
    }

    /// What some actions do, with their settings.
    ///
    /// # Arguments
    ///
    /// * `names` - The actions.
    ///
    /// # Errors
    ///
    /// Fails if one of them is not there.
    pub(super) fn describe_actions(&mut self, names: &[ActionName]) -> Result<String, String> {
        let described = names.iter().map(|name| self.describe_action(name));
        let described = described.collect::<Result<Vec<_>, _>>()?;
        Ok(format!("{:#}", Value::Array(described)))
    }

    /// Runs actions in order, as one change. It may take several frames.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `label` - What the user reads to undo them.
    /// * `calls` - The actions, with their settings.
    ///
    /// # Errors
    ///
    /// Fails if one of them does. Nothing is then changed.
    pub(super) fn run_actions(
        &mut self,
        ctx: &Context,
        label: &str,
        calls: Vec<ActionCall>,
    ) -> Result<Outcome, String> {
        self.check_dialog()?;
        self.check_gesture(ctx)?;
        let name = format!("{label} ({})", tr("AI"));
        let steps = calls.into_iter().map(RunStep::Asked).collect();
        let run = self.begin_actions(Owner::Assistant, name, steps);
        let done = self.go_on_for_assistant(ctx, run)?;
        Ok(done.map_or(Outcome::Later(Step::Actions), Outcome::Now))
    }

    /// Goes on with the actions that did not fit in the last frame. Returns what they did, once they
    /// are done.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    ///
    /// # Errors
    ///
    /// Fails if one of them does, or if the user stopped them. Nothing is then changed.
    pub(super) fn go_on_with_run(&mut self, ctx: &Context) -> Result<Option<String>, String> {
        let is_its_own = |run: &mut ActionRun| run.is_for(Owner::Assistant);
        let run = self.action_run.take_if(is_its_own);
        let run = run.ok_or("the user stopped it. Nothing was changed in the scene.")?;
        self.go_on_for_assistant(ctx, run)
    }

    /// Runs actions until the frame has worked enough. Returns what they did, once they are done.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `run` - The actions.
    ///
    /// # Errors
    ///
    /// Fails if one of them does. Nothing is then changed.
    fn go_on_for_assistant(
        &mut self,
        ctx: &Context,
        run: ActionRun,
    ) -> Result<Option<String>, String> {
        let mut done = match self.go_on_with_actions(run) {
            Progress::Done(done) => done,
            Progress::Failed(error) => {
                return Err(format!("{error}. Nothing was changed in the scene."));
            }
            Progress::Later(run) => {
                self.action_run = Some(*run);
                return Ok(None);
            }
        };
        let mut text = self.report_done(&done);
        for done in &mut done {
            self.follow_requests(ctx, &mut done.requests);
        }
        if self.game.is_some() {
            text += "The game is started: this will be lost when it stops.\n";
        }
        Ok(Some(text))
    }

    /// Checks the settings that an AI gave to an action.
    ///
    /// # Arguments
    ///
    /// * `call` - The action, with its settings.
    /// * `done` - What those before did.
    ///
    /// # Errors
    ///
    /// Fails if it does not have these settings.
    pub(crate) fn input_of(
        &mut self,
        call: &ActionCall,
        done: &[ActionResult],
    ) -> Result<ActionInput, String> {
        let action = self.ready_action(&call.action)?.action;
        let info = (action.descriptor().type_info)();
        let settings = with_results(Some(info), Value::Object(call.settings.clone()), done)?;
        check_settings(&action.descriptor(), &settings)?;
        if let Some(kind) = settings["kind"].as_str() {
            let kinds = self.kinds_of(&action)?;
            if !kinds.is_empty() {
                let kind = find_kind(&kinds, kind)?;
                let given = settings.get("settings").filter(|given| !given.is_null());
                given.map_or(Ok(()), |given| check_settings(&kind.settings, given))?;
            }
        }
        Ok(ActionInput::Settings(settings))
    }

    /// A line for each action that was run, with the objects that it changed and what it found.
    ///
    /// # Arguments
    ///
    /// * `done` - What each of them did.
    fn report_done(&self, done: &[ActionResult]) -> String {
        let lines = done.iter().enumerate();
        let lines = lines.map(|(index, done)| {
            let world = self.world();
            let shown = done.shown.iter().filter(|entity| world.is_alive(**entity));
            let shown = shown.map(|entity| format!(" {entity:?}"));
            let shown = shown.collect::<String>();
            let answer = match &done.answer {
                Value::Null => String::new(),
                answer => format!(" {answer}"),
            };
            format!("{} {}: done{shown}{answer}\n", index + 1, done.id)
        });
        lines.collect()
    }

    /// Everything that can be done, in the order of the plugins. An action whose code panics is left
    /// out, and stops until its plugin is reloaded.
    fn catalog(&mut self) -> Vec<Entry> {
        let mut entries = Vec::new();
        for ready in self.panels.actions(&self.engine) {
            if !ready.is_ready {
                continue;
            }
            let action = ready.action;
            let kinds = match self.kinds_of(&action) {
                Ok(kinds) => kinds,
                Err(error) => {
                    self.stop_action(ready.id, &error);
                    continue;
                }
            };
            let entry = |kind, label, settings: &ComponentDescriptor| Entry {
                id: ready.id,
                kind,
                label,
                about: about(settings),
            };
            entries.push(entry(None, action.label(), &action.descriptor()));
            let kinds = kinds.iter();
            entries.extend(kinds.map(|it| entry(Some(it.settings.id), it.label, &it.settings)));
        }
        entries
    }

    /// See [`Action::kinds`](editor_api::Action::kinds).
    ///
    /// # Arguments
    ///
    /// * `action` - The action.
    ///
    /// # Errors
    ///
    /// Fails if it panics.
    fn kinds_of(&mut self, action: &Arc<dyn RegisteredAction>) -> Result<Vec<ActionKind>, String> {
        Ok(self.call_plugin(|ctx| action.kinds(ctx))?.result)
    }

    /// Why an action of a menu cannot be done now, as the user would do it. One that is in no menu
    /// needs settings to tell.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    fn usual_problem(&mut self, id: &str) -> Option<String> {
        let ready = self.ready_action(id).ok()?;
        let has_line = !ready.action.lines().is_empty();
        has_line.then(|| self.problem_of(&ready, 0)).flatten()
    }

    /// What a search says about an action.
    ///
    /// # Arguments
    ///
    /// * `entry` - Its line of the catalog.
    fn line(&mut self, entry: &Entry) -> String {
        let kind = entry.kind.map(|kind| format!(" kind {kind}"));
        let problem = self.usual_problem(entry.id);
        let problem = problem.map(|problem| format!(" (as things are: {problem})"));
        format!(
            "{}{} {:?}: {}{}\n",
            entry.id,
            kind.unwrap_or_default(),
            entry.label,
            first_sentence(&entry.about),
            problem.unwrap_or_default(),
        )
    }

    /// What an action does, with its settings and those of the kind that was asked for.
    ///
    /// # Arguments
    ///
    /// * `name` - The action.
    ///
    /// # Errors
    ///
    /// Fails if it is not there.
    fn describe_action(&mut self, name: &ActionName) -> Result<Value, String> {
        let action = self.ready_action(&name.action)?.action;
        let kinds = self.kinds_of(&action)?;
        let descriptor = action.descriptor();
        let problem = self.usual_problem(&name.action);
        let world = WorldView::new(self.engine.world());
        let mut description = json!({
            "action": name.action,
            "label": action.label(),
            "about": about(&descriptor),
            "settings": describe_settings(world, &descriptor, Some(action.look())),
        });
        if let Some(problem) = problem {
            description["as things are"] = problem.into();
        }
        match &name.kind {
            Some(kind) => {
                let kind = find_kind(&kinds, kind)?;
                description["kind"] = json!({
                    "kind": kind.settings.id,
                    "label": kind.label,
                    "about": about(&kind.settings),
                    "settings": describe_settings(world, &kind.settings, kind.look.as_ref()),
                });
            }
            None if !kinds.is_empty() => {
                let kinds = kinds.iter().map(|kind| {
                    let about = first_sentence(&about(&kind.settings)).to_owned();
                    (kind.settings.id.to_owned(), about.into())
                });
                description["kinds"] = kinds.collect::<Map<_, _>>().into();
            }
            None => {}
        }
        Ok(description)
    }
}

impl Entry {
    /// How much a word is about it. 0 if it does not have the word.
    ///
    /// # Arguments
    ///
    /// * `word` - One of those that [`words_of`] gives.
    fn score(&self, word: &str) -> u32 {
        let kind = self.kind.unwrap_or_default();
        let names = [self.id, kind, self.label, tr(self.label)].map(words_of);
        let names: HashSet<_> = names.into_iter().flatten().collect();
        let about = words_of(&self.about);
        let is_like = |words: &HashSet<String>| words.iter().any(|it| is_like(it, word));
        let name = match names.contains(word) {
            true => IN_NAME,
            false if is_like(&names) => LIKE_NAME,
            false => 0,
        };
        let about = match about.contains(word) {
            true => IN_ABOUT,
            false if is_like(&about) => LIKE_ABOUT,
            false => 0,
        };
        name + about
    }
}

/// Every id, by feature.
///
/// # Arguments
///
/// * `entries` - The catalog.
fn overview(entries: &[Entry]) -> String {
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.kind.is_none()) {
        let feature = entry
            .id
            .split_once('.')
            .map_or(entry.id, |(feature, _)| feature);
        let is_kind = |other: &&Entry| other.id == entry.id && other.kind.is_some();
        let kinds = match entries.iter().filter(is_kind).count() {
            0 => String::new(),
            count => format!(" ({count} kinds)"),
        };
        let group = groups.entry(feature).or_default();
        group.push(format!("{}{kinds}", entry.id));
    }
    let lines = groups.values().map(|ids| ids.join(", ") + "\n");
    super::some_or(lines.collect(), "no action")
}

/// The words of a text, without those that are too short, in lower case.
///
/// # Arguments
///
/// * `text` - Any text, or an id.
fn words_of(text: &str) -> HashSet<String> {
    let words = text.split(|letter: char| !letter.is_alphanumeric());
    let words = words.filter(|word| word.chars().count() >= SHORTEST_WORD);
    words.map(str::to_lowercase).collect()
}

/// Whether one of two words starts with the other, such as `edge` and `edges`.
///
/// # Arguments
///
/// * `one` - A word.
/// * `other` - The other one.
fn is_like(one: &str, other: &str) -> bool {
    one.starts_with(other) || other.starts_with(one)
}

/// What the code says about an action.
///
/// # Arguments
///
/// * `settings` - Its type.
fn about(settings: &ComponentDescriptor) -> String {
    let docs = (settings.type_info)().docs();
    plain(docs.unwrap_or_default())
}

/// The start of a text, up to the end of its first sentence.
///
/// # Arguments
///
/// * `text` - The text.
fn first_sentence(text: &str) -> &str {
    let end = text.find(". ").map_or(text.len(), |end| end + 1);
    &text[..end]
}

/// Finds a kind by its id.
///
/// # Arguments
///
/// * `kinds` - Those of the action.
/// * `id` - The one to find.
///
/// # Errors
///
/// Fails with those that there are.
fn find_kind<'a>(kinds: &'a [ActionKind], id: &str) -> Result<&'a ActionKind, String> {
    let found = kinds.iter().find(|kind| kind.settings.id == id);
    found.ok_or_else(|| {
        let known: Vec<_> = kinds.iter().map(|kind| kind.settings.id).collect();
        format!("there is no kind `{id}`, only: {}", known.join(", "))
    })
}

/// Settings where each `$1` is the object of the first action, and so on. In a list, it stands for
/// all of its objects. `$1.name` is a part of its answer. Other texts, such as names, stay as they are.
///
/// # Arguments
///
/// * `info` - The type of the settings. Everything is replaced in what has no known type.
/// * `settings` - The settings, or a part of them.
/// * `done` - What the actions did.
///
/// # Errors
///
/// Fails if there is no such action before, or if it changed no object.
fn with_results(
    info: Option<&'static TypeInfo>,
    settings: Value,
    done: &[ActionResult],
) -> Result<Value, String> {
    match settings {
        Value::String(text) if let Some(answer) = answer_of(&text, done)? => Ok(answer),
        Value::String(text) if can_be_object(info) => match result_of(&text, done)? {
            Some(objects) => Ok(json!(objects.last())),
            None => Ok(Value::String(text)),
        },
        Value::Array(items) => {
            let info = item_type(info);
            let mut replaced = Vec::new();
            for item in items {
                let text = item.as_str().filter(|_| can_be_object(info));
                match result_of(text.unwrap_or_default(), done)? {
                    Some(objects) => replaced.extend(objects.iter().map(|object| json!(object))),
                    None => replaced.push(with_results(info, item, done)?),
                }
            }
            Ok(replaced.into())
        }
        Value::Object(fields) => {
            let fields = fields.into_iter().map(|(name, value)| {
                let value = with_results(field_type(info, &name), value, done)?;
                Ok((name, value))
            });
            Ok(Value::Object(fields.collect::<Result<_, String>>()?))
        }
        other => Ok(other),
    }
}

/// Whether a text of this type can be the id of an object.
///
/// # Arguments
///
/// * `info` - The type, if it is known.
fn can_be_object(info: Option<&'static TypeInfo>) -> bool {
    let info = info.map(|info| inside_option(info).unwrap_or(info));
    info.is_none_or(|info| info.is::<Entity>() || info.is::<ActionSettings>())
}

/// The type of what a list has.
///
/// # Arguments
///
/// * `info` - The one of the list, if it is known.
fn item_type(info: Option<&'static TypeInfo>) -> Option<&'static TypeInfo> {
    match info? {
        TypeInfo::List(info) => info.item_info(),
        TypeInfo::Array(info) => info.item_info(),
        _ => None,
    }
}

/// The type of a field.
///
/// # Arguments
///
/// * `info` - The one of the structure, if it is known.
/// * `name` - The one of the field.
fn field_type(info: Option<&'static TypeInfo>, name: &str) -> Option<&'static TypeInfo> {
    match info? {
        TypeInfo::Struct(info) => info.field(name)?.type_info(),
        _ => None,
    }
}

/// The part of an answer that a text such as `$1.faces` stands for, or all of it for `$1.answer`.
/// `None` for any other text, such as a price.
///
/// # Arguments
///
/// * `text` - The text.
/// * `done` - What the actions did.
///
/// # Errors
///
/// Fails if there is no such action before, or if its answer does not have this.
fn answer_of(text: &str, done: &[ActionResult]) -> Result<Option<Value>, String> {
    let parts = text.strip_prefix('$').and_then(|text| text.split_once('.'));
    let Some((Ok(number), path)) = parts.map(|(number, path)| (number.parse::<usize>(), path))
    else {
        return Ok(None);
    };
    if !path.starts_with(char::is_alphabetic) {
        return Ok(None);
    }
    let result = number.checked_sub(1).and_then(|index| done.get(index));
    let result = result.ok_or_else(|| format!("there is no action {number} before this one"))?;
    let found = path.split('.').try_fold(&result.answer, |value, name| {
        let item = name.parse().ok().and_then(|index: usize| value.get(index));
        value.get(name).or(item)
    });
    let found = found.or((path == "answer").then_some(&result.answer));
    let found = found.filter(|answer| !answer.is_null());
    let missing = || {
        format!(
            "action {number} answered {}, without `{path}`",
            result.answer
        )
    };
    found.cloned().map(Some).ok_or_else(missing)
}

/// The objects that a text such as `$1` stands for. `None` for any other text.
///
/// # Arguments
///
/// * `text` - The text.
/// * `done` - What the actions did.
///
/// # Errors
///
/// Fails if there is no such action before, or if it changed no object.
fn result_of<'a>(text: &str, done: &'a [ActionResult]) -> Result<Option<&'a [Entity]>, String> {
    let number = text.strip_prefix('$');
    let Some(number) = number.and_then(|number| number.parse::<usize>().ok()) else {
        return Ok(None);
    };
    let result = number.checked_sub(1).and_then(|index| done.get(index));
    let result = result.ok_or_else(|| format!("there is no action {number} before this one"))?;
    match &*result.shown {
        [] => Err(format!("action {number} gave no object")),
        shown => Ok(Some(shown)),
    }
}
