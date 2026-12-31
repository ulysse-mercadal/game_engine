//! Lets an AI use the editor like the user does, when the user allows it.
//!
//! Calls come from other threads and are answered between two frames, one after the other.
//! Some take several frames, such as a click.

mod actions;
mod hands;
mod picture;
mod project;
mod scene;
mod values;

use crate::Editor;
use crate::menus::Line;
use crate::views::Views;
use ai_link::{Call, GameAction, Host, Job, Place, Reply};
use editor_api::egui::Context;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{GameState, Level};
use hands::Hands;
use picture::Picture;
use std::path::Path;
use std::time::{Duration, Instant};

/// The longest that an AI can wait in one call, in seconds.
const LONGEST_WAIT: f32 = 30.0;
/// How often to check that AIs find this editor.
const KEEP_PERIOD: Duration = Duration::from_secs(2);
/// For the window to show what the last input did.
const FRAMES_AFTER: u8 = 3;

/// The connection with the programs of AIs.
pub struct Assistant {
    host: Host,
    current: Option<Work>,
    /// Those that the user knows about.
    clients: Vec<String>,
    /// When AIs were last sure to find this editor.
    last_kept: Instant,
}

/// A call that takes several frames.
struct Work {
    job: Job,
    step: Step,
    /// What was in the messages before.
    messages: Vec<(String, usize)>,
}

enum Step {
    /// Until the hands did everything, then this many frames.
    Input(u8),
    /// Reads the window once it was drawn again.
    Window(Option<String>, u8),
    /// Until the scene is whole and was drawn this many times, then takes a picture.
    Scene(u8),
    Picture(Picture),
    Until(Instant),
    /// Until the actions of [`Editor::run_actions`] are done.
    Actions,
}

/// What to do about a call.
enum Outcome {
    Now(String),
    Later(Step),
}

impl From<String> for Outcome {
    fn from(text: String) -> Self {
        Self::Now(text)
    }
}

impl Editor {
    /// Listens to the AIs of this computer.
    ///
    /// The window starts to gather the names of what is in it, which it only does on
    /// demand.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `folder` - Where they look for the editor, see [`Place::folder`].
    ///
    /// # Errors
    ///
    /// Fails if the connection cannot be opened.
    pub fn allow_ai(&mut self, ctx: &Context, folder: &Path) -> std::io::Result<()> {
        ctx.enable_accesskit();
        ctx.plugin_or_default::<Hands>();
        let ctx = ctx.clone();
        let host = Host::open(folder, move || ctx.request_repaint())?;
        self.preferences.allows_ai = true;
        self.assistant = Some(Assistant {
            host,
            current: None,
            clients: Vec::new(),
            last_kept: Instant::now(),
        });
        Ok(())
    }

    /// Follows what the user chose, then does what AIs ask. To call at each frame.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn run_assistant(&mut self, ctx: &Context) {
        self.follow_permission(ctx);
        let Some(mut assistant) = self.assistant.take() else {
            return;
        };
        if assistant.last_kept.elapsed() >= KEEP_PERIOD {
            assistant.last_kept = Instant::now();
            assistant.host.keep_place();
        }
        self.report_clients(&mut assistant);
        assistant.current = match assistant.current.take() {
            Some(work) => self.go_on_with(ctx, work),
            None => None,
        };
        while assistant.current.is_none()
            && let Some(job) = assistant.host.next_job()
        {
            assistant.current = self.start(ctx, job);
        }
        if assistant.current.is_some() {
            ctx.request_repaint();
        }
        self.assistant = Some(assistant);
    }

    /// Opens the connection once the user allows it, and closes it once they do not
    /// anymore.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    fn follow_permission(&mut self, ctx: &Context) {
        if !self.preferences.allows_ai {
            if self.assistant.take().is_some() {
                ctx.plugin_or_default::<Hands>().lock().stop();
                self.cancel_assistant();
            }
        } else if self.assistant.is_none() {
            let folder =
                Place::folder().ok_or_else(|| tr("no folder was found for the user").into());
            let opened = folder.and_then(|folder| {
                let opened = self.allow_ai(ctx, &folder);
                opened.map_err(|error| error.to_string())
            });
            if let Err(error) = opened {
                self.preferences.allows_ai = false;
                self.report(
                    "AI",
                    tr_with(
                        "The connection cannot be opened: {error}",
                        &[("error", &error)],
                    ),
                );
            }
        }
    }

    /// Tells the user which AIs came and left since the last frame.
    ///
    /// # Arguments
    ///
    /// * `assistant` - The connection.
    fn report_clients(&mut self, assistant: &mut Assistant) {
        let clients = assistant.host.clients();
        let mut old = std::mem::replace(&mut assistant.clients, clients.clone());
        for client in clients {
            match old.iter().position(|it| *it == client) {
                Some(known) => _ = old.remove(known),
                None => {
                    let text = tr_with("{client} is connected", &[("client", &client)]);
                    self.messages.add(Level::Information, "AI", text);
                }
            }
        }
        for client in old {
            let text = tr_with("{client} left", &[("client", &client)]);
            self.messages.add(Level::Information, "AI", text);
        }
    }

    /// Names of the AIs that are connected. `None` if the user does not allow them.
    pub(crate) fn assistants(&self) -> Option<&[String]> {
        self.assistant.as_ref().map(|assistant| &*assistant.clients)
    }

    /// Starts what an AI asks for. Returns the work that remains, if it cannot be
    /// answered at once.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `job` - What it asks for.
    fn start(&mut self, ctx: &Context, mut job: Job) -> Option<Work> {
        let messages = self.known_messages();
        let call = std::mem::replace(&mut job.call, Err(String::new()));
        let outcome = call.and_then(|call| self.answer_call(ctx, call));
        match outcome {
            Ok(Outcome::Later(step)) => Some(Work {
                job,
                step,
                messages,
            }),
            Ok(Outcome::Now(text)) => {
                job.answer(self.with_problems(Reply::text(text), &messages));
                None
            }
            Err(error) => {
                job.answer(self.with_problems(Reply::error(error), &messages));
                None
            }
        }
    }

    /// Goes on with the work of a call. Returns it as long as it is not done.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `work` - The work.
    fn go_on_with(&mut self, ctx: &Context, mut work: Work) -> Option<Work> {
        let is_waiting = self.views.as_ref().is_some_and(Views::is_waiting);
        let reply = match &mut work.step {
            _ if work.job.is_late() => {
                ctx.plugin_or_default::<Hands>().lock().stop();
                self.cancel_assistant();
                Some(Reply::error("it took too long"))
            }
            Step::Input(frames) => {
                let is_done = ctx.plugin_or_default::<Hands>().lock().is_done();
                (is_done && is_over(frames)).then(|| Reply::text("done"))
            }
            Step::Window(search, frames) => is_over(frames).then(|| {
                let hands = ctx.plugin_or_default::<Hands>();
                Reply::text(hands.lock().describe(search.as_deref()))
            }),
            Step::Scene(frames) => {
                if is_over(frames) && !is_waiting {
                    work.step = Step::Picture(Picture::take(ctx));
                }
                None
            }
            Step::Picture(picture) => picture.reply(),
            Step::Actions => {
                work.job.is_going_on();
                let done = self.go_on_with_run(ctx).transpose();
                done.map(|done| done.map_or_else(Reply::error, Reply::text))
            }
            Step::Until(end) => (Instant::now() >= *end).then(|| Reply::text("done")),
        };
        match reply {
            Some(reply) => {
                let reply = self.with_problems(reply, &work.messages);
                work.job.answer(reply);
                None
            }
            None => Some(work),
        }
    }

    fn known_messages(&self) -> Vec<(String, usize)> {
        let messages = self.messages.iter();
        messages.map(|it| (it.text.clone(), it.count)).collect()
    }

    /// Tells what went wrong meanwhile, for the AI not to have to look for it.
    ///
    /// # Arguments
    ///
    /// * `reply` - The answer.
    /// * `known` - The messages before the call, with how many times each was there.
    fn with_problems(&self, mut reply: Reply, known: &[(String, usize)]) -> Reply {
        let is_new = |text: &str, count| !known.iter().any(|it| it.0 == text && it.1 == count);
        let problems = self.messages.iter().filter(|message| {
            message.level > Level::Information && is_new(&message.text, message.count)
        });
        let problems = problems.map(|message| format!("{}: {}", message.source, message.text));
        let problems: Vec<_> = problems.collect();
        if !problems.is_empty() {
            let text = format!("New problems in the editor:\n{}", problems.join("\n"));
            reply.content.extend(Reply::text(text).content);
        }
        reply
    }

    /// Starts to use the mouse or the keyboard as a call asks for.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `call` - The call.
    ///
    /// # Errors
    ///
    /// Fails if the editor waits for the end of a text, or if the call cannot be done.
    fn use_hands(&self, ctx: &Context, call: &Call) -> Result<Outcome, String> {
        if let Some(text) = self.waiting_text() {
            return Err(text);
        }
        ctx.plugin_or_default::<Hands>().lock().start(call)?;
        Ok(Outcome::Later(Step::Input(FRAMES_AFTER)))
    }

    /// Does what a call asks for, or its first part.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `call` - The call.
    fn answer_call(&mut self, ctx: &Context, call: Call) -> Result<Outcome, String> {
        match call {
            Call::DescribeEditor {} => Ok(self.describe(ctx).into()),
            Call::ListObjects { search } => Ok(self.list_objects(search.as_deref()).into()),
            Call::ReadObjects { objects } => self.read_objects(&objects).map(Outcome::Now),
            Call::ListComponents { search } => Ok(self.list_components(search.as_deref()).into()),
            Call::ChangeScene { label, changes } => {
                self.check_dialog()?;
                self.check_gesture(ctx)?;
                self.change_scene(label, changes).map(Outcome::Now)
            }
            Call::SearchActions { words } => {
                Ok(Outcome::Now(self.search_actions(words.as_deref())))
            }
            Call::DescribeActions { actions } => self.describe_actions(&actions).map(Outcome::Now),
            Call::RunActions { label, actions } => self.run_actions(ctx, &label, actions),
            Call::SelectObjects { objects } => {
                self.check_gesture(ctx)?;
                self.select_objects(&objects).map(Outcome::Now)
            }
            Call::ListMenus {} => Ok(self.list_menus().into()),
            Call::UseMenu { item } => self.use_menu(ctx, &item),
            Call::NewScene { unsaved } => {
                self.check_gesture(ctx)?;
                self.replace_scene(None, unsaved).map(Outcome::Now)
            }
            Call::OpenScene { path, unsaved } => {
                self.check_gesture(ctx)?;
                self.replace_scene(Some(&path), unsaved).map(Outcome::Now)
            }
            Call::SaveScene { path, replace } => {
                self.check_gesture(ctx)?;
                self.save_for_ai(path.as_deref(), replace).map(Outcome::Now)
            }
            Call::ControlGame { action } => self.control_game(ctx, action),
            Call::Wait { seconds } => {
                let end = Instant::now() + duration(seconds, LONGEST_WAIT)?;
                Ok(Outcome::Later(Step::Until(end)))
            }
            Call::TakeScreenshot {} => Ok(Outcome::Later(Step::Scene(1))),
            Call::ReadWindow { search } => Ok(Outcome::Later(Step::Window(search, 1))),
            Call::Click { .. }
            | Call::MoveMouse { .. }
            | Call::Drag { .. }
            | Call::Scroll { .. }
            | Call::TypeText { .. }
            | Call::PressKeys { .. } => self.use_hands(ctx, &call),
            Call::ReadMessages {} => Ok(self.read_messages().into()),
            Call::ListFiles { search } => Ok(self.list_files(search.as_deref()).into()),
            Call::ReadFile { path } => self.read_file(&path).map(Outcome::Now),
            Call::WriteFile { path, content } => {
                self.check_gesture(ctx)?;
                self.write_file(ctx, &path, &content).map(Outcome::Now)
            }
        }
    }

    /// Refuses while a dialog is open.
    fn check_dialog(&self) -> Result<(), String> {
        match self.dialog {
            None => Ok(()),
            Some(_) => Err("a dialog is open: answer it first, with read_window and click".into()),
        }
    }

    /// Refuses in the middle of a change of the user, which would be mixed with another one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    fn check_gesture(&self, ctx: &Context) -> Result<(), String> {
        let is_changing = self.is_in_gesture(ctx) || self.is_pressing(ctx);
        match is_changing || self.is_running_actions() {
            false => Ok(()),
            true => Err("the user is in the middle of a change: try again later".into()),
        }
    }

    fn list_menus(&mut self) -> String {
        let mut text = String::new();
        for menu in self.menus() {
            text += &format!("{}\n", menu.title);
            for item in menu.lines.into_iter().filter_map(Line::item) {
                let checked = if item.is_checked { ", on" } else { "" };
                let disabled = if item.is_enabled { "" } else { ", not now" };
                let id = item.choice.id();
                text += &format!("  {id} \"{}\"{checked}{disabled}\n", item.label);
            }
        }
        text
    }

    /// Uses an item of the menus, as if the user had clicked it. What is being written is not a
    /// change yet, but it will be, so the scene can already be saved.
    ///
    /// The answer comes some frames later, since panels do things with it at the next
    /// one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `id` - The id of the item.
    fn use_menu(&mut self, ctx: &Context, id: &str) -> Result<Outcome, String> {
        self.check_dialog()?;
        self.check_gesture(ctx)?;
        let menus = self.menus().into_iter().flat_map(|menu| menu.lines);
        let item = menus
            .filter_map(Line::item)
            .find(|item| item.choice.id() == id);
        let item = item.ok_or_else(|| format!("no item has the id `{id}`, see list_menus"))?;
        let is_writing = ctx.text_edit_focused() && self.game.is_none();
        let is_ready = item.is_enabled || (is_writing && item.choice.is_about_files());
        if !is_ready {
            return Err(format!("`{id}` cannot be used now"));
        }
        self.choose_from_toolbar(ctx, item.choice);
        Ok(Outcome::Later(Step::Input(FRAMES_AFTER)))
    }

    /// Starts, pauses or stops the game.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `action` - What to do.
    fn control_game(&mut self, ctx: &Context, action: GameAction) -> Result<Outcome, String> {
        self.check_gesture(ctx)?;
        let state = self.game_state();
        match (action, state) {
            (GameAction::Start, GameState::Stopped) => {
                self.check_dialog()?;
                self.start_game();
                if self.game_state() == GameState::Stopped {
                    return Err("the game cannot start".into());
                }
            }
            (GameAction::Start, _) => return Err("the game is already started".into()),
            (_, GameState::Stopped) => return Err("there is no game, start it first".into()),
            (GameAction::Pause, _) => self.pause_game(true),
            (GameAction::Resume, _) => self.pause_game(false),
            (GameAction::Step, _) => self.step_game(),
            (GameAction::Stop, _) => self.stop_game(),
        }
        Ok(Outcome::Later(Step::Input(FRAMES_AFTER)))
    }

    fn read_messages(&self) -> String {
        let lines = self.messages.iter().map(|message| {
            let count = match message.count {
                1 => String::new(),
                count => format!(" ({count} times)"),
            };
            format!(
                "{:?} {}: {}{count}\n",
                message.level, message.source, message.text
            )
        });
        some_or(lines.collect(), "no message")
    }
}

/// Whether there is no frame left to wait for. If there are some, one of them is over.
///
/// # Arguments
///
/// * `frames` - The frames that are left.
fn is_over(frames: &mut u8) -> bool {
    let is_over = *frames == 0;
    *frames = frames.saturating_sub(1);
    is_over
}

/// A time that an AI chose.
///
/// # Arguments
///
/// * `seconds` - The time.
/// * `longest` - The most seconds that are allowed.
fn duration(seconds: f32, longest: f32) -> Result<Duration, String> {
    let is_valid = (0.0..=longest).contains(&seconds);
    let error = || format!("`seconds` must be between 0 and {longest}");
    is_valid
        .then(|| Duration::from_secs_f32(seconds))
        .ok_or_else(error)
}

/// A text, or another one if it is empty.
///
/// # Arguments
///
/// * `text` - The text.
/// * `empty` - The other one.
fn some_or(text: String, empty: &str) -> String {
    match text.is_empty() {
        true => empty.to_owned(),
        false => text,
    }
}

/// Whether a text has another one, whatever their case. Everything has nothing.
///
/// # Arguments
///
/// * `text` - The text.
/// * `wanted` - The one to find in it. `None` finds everything.
fn has(text: &str, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| text.to_lowercase().contains(&wanted.to_lowercase()))
}
