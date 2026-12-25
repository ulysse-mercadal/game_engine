use super::{duration, has, some_or};
use ai_link::{Button, Call, Modifier, Target};
use editor_api::egui::accesskit::{Node, NodeId, Role, Toggled};
use editor_api::egui::{
    Context, Event, FullOutput, Key, LayerId, Modifiers, MouseWheelSource, MouseWheelUnit, Plugin,
    PointerButton, Pos2, RawInput, Rect, TouchPhase, Vec2, pos2,
};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// The longest that keys are held, in seconds.
const LONGEST_HOLD: f32 = 10.0;
/// A drag goes through this many points, since what is on the way can react.
const DRAG_STEPS: usize = 8;
const MOST_CLICKS: u8 = 3;
const MOST_LINES: f32 = 100.0;

/// Moves the mouse and presses the keys in place of the user, and knows what the window shows.
#[derive(Default)]
pub struct Hands {
    left: VecDeque<Beat>,
    /// What the last frame showed, in the order of the window.
    elements: Vec<Element>,
    window: Option<Rect>,
}

/// What happens during one frame.
enum Beat {
    Events(Vec<Event>),
    /// Nothing changes for this long.
    Hold(Duration),
    Until(Instant),
}

/// Something in the window, with what a person can tell about it.
struct Element {
    id: NodeId,
    role: Role,
    name: String,
    value: String,
    /// The part that can be seen, which can be empty.
    area: Rect,
    /// Such as `selected`.
    states: Vec<&'static str>,
}

impl Plugin for Hands {
    fn debug_name(&self) -> &'static str {
        "assistant hands"
    }

    /// The window is told that it has the focus, since it may be behind the one of the
    /// AI, and the moves of the real mouse are ignored.
    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(beat) = self.left.pop_front() else {
            return;
        };
        input.focused = true;
        input
            .events
            .retain(|event| !is_from_mouse(event) || is_release(event));
        match beat {
            Beat::Events(events) => input.events.extend(events),
            Beat::Hold(time) => self.left.push_front(Beat::Until(Instant::now() + time)),
            Beat::Until(end) if Instant::now() < end => self.left.push_front(Beat::Until(end)),
            Beat::Until(_) => {}
        }
        ctx.request_repaint();
    }

    /// Of each element, only the part that is not hidden is kept: the edge of a list can
    /// hide the rest, for instance.
    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        let window = ctx.content_rect();
        self.window = Some(window);
        let Some(update) = &output.platform_output.accesskit_update else {
            return;
        };
        let seen = seen_areas(ctx);
        let elements = update.nodes.iter().filter_map(|(id, node)| {
            let mut element = element(*id, node)?;
            element.area = element.area.intersect(window);
            if let Some((layer, area)) = seen.get(id) {
                element.area = element.area.intersect(*area);
                let top = ctx.layer_id_at(element.area.center());
                if top.is_some_and(|top| top != *layer) {
                    element.area = Rect::NOTHING;
                }
            }
            Some(element)
        });
        self.elements = elements.collect();
    }
}

impl Hands {
    /// Does what a call asks during the next frames.
    ///
    /// # Arguments
    ///
    /// * `call` - What the AI asks for.
    ///
    /// # Errors
    ///
    /// Fails if the place is out of the window, if the element is gone or out of sight, if
    /// a key is unknown, or if the clicks, the lines or the seconds are out of their
    /// limits.
    pub fn start(&mut self, call: &Call) -> Result<(), String> {
        let beats = match call {
            Call::Click {
                target,
                button,
                count,
                modifiers,
            } => click(self.place(target)?, *button, *count, held(modifiers))?,
            Call::MoveMouse { target } => vec![moved(self.place(target)?)],
            Call::Drag {
                from,
                to,
                button,
                modifiers,
            } => {
                let ends = [self.place(from)?, self.place(to)?];
                drag(ends, *button, held(modifiers))
            }
            Call::Scroll {
                target,
                lines,
                modifiers,
            } => scroll(self.place(target)?, *lines, held(modifiers))?,
            Call::TypeText { text } => vec![Beat::Events(vec![Event::Text(text.clone())])],
            Call::PressKeys {
                keys,
                modifiers,
                seconds,
            } => press(keys, held(modifiers), duration(*seconds, LONGEST_HOLD)?)?,
            _ => Vec::new(),
        };
        self.left.extend(beats);
        Ok(())
    }

    /// Whether everything that was asked for is done.
    pub fn is_done(&self) -> bool {
        self.left.is_empty()
    }

    /// Gives the mouse and the keyboard back to the user, with nothing held.
    ///
    /// What was pressed is released.
    pub fn stop(&mut self) {
        let releases = self.left.drain(..).filter_map(|beat| match beat {
            Beat::Events(events) => Some(events),
            _ => None,
        });
        let releases = releases.flatten().filter(is_release).collect();
        self.left = VecDeque::from([Beat::Events(releases)]);
    }

    /// What the window shows, one element on each line.
    ///
    /// # Arguments
    ///
    /// * `search` - A text that the elements must have. `None` for all of them.
    pub fn describe(&self, search: Option<&str>) -> String {
        let wanted = |it: &&Element| has(&it.name, search) || has(&it.value, search);
        let lines = self.elements.iter().filter(wanted).map(Element::describe);
        some_or(lines.collect(), "nothing in the window has this text")
    }

    /// Where something is in the window.
    ///
    /// # Arguments
    ///
    /// * `target` - What to find.
    fn place(&self, target: &Target) -> Result<Pos2, String> {
        match target {
            Target::Point { x, y } => {
                let point = pos2(*x, *y);
                let is_inside = self.window.is_some_and(|window| window.contains(point));
                let error = || "this point is not in the window".to_owned();
                is_inside.then_some(point).ok_or_else(error)
            }
            Target::Element { element: id } => {
                let found = self.elements.iter().find(|it| it.id.0.to_string() == *id);
                let error = || format!("`{id}` is not in the window anymore, see read_window");
                let found = found.ok_or_else(error)?;
                let error =
                    || format!("`{id}` is out of sight: scroll to it, or close what is above");
                found.place().ok_or_else(error)
            }
        }
    }
}

impl Element {
    /// Where to click on it, if it can be seen.
    fn place(&self) -> Option<Pos2> {
        self.area.is_positive().then(|| self.area.center())
    }

    fn describe(&self) -> String {
        let Self { id, role, name, .. } = self;
        let value = match self.value.is_empty() {
            true => String::new(),
            false => format!(" = {:?}", self.value),
        };
        let states: String = self
            .states
            .iter()
            .map(|state| format!(", {state}"))
            .collect();
        let place = match self.place() {
            Some(Pos2 { x, y }) => format!("at {x:.0},{y:.0}"),
            None => "out of sight".to_owned(),
        };
        format!("{} {role:?} {name:?}{value} {place}{states}\n", id.0)
    }
}

/// Where each widget of the last frame reacts to the mouse, and on which layer.
///
/// # Arguments
///
/// * `ctx` - The window.
fn seen_areas(ctx: &Context) -> HashMap<NodeId, (LayerId, Rect)> {
    ctx.viewport(|viewport| {
        let widgets = viewport.prev_pass.widgets.layers();
        let areas = widgets.flat_map(|(layer, widgets)| {
            let areas = widgets
                .iter()
                .map(|widget| (widget.id, widget.interact_rect));
            areas.map(|(id, area)| (id.accesskit_id(), (*layer, area)))
        });
        areas.collect()
    })
}

/// What an AI reads about a part of the window. `None` for what says nothing, such as a
/// frame around others, or the lines of a text, which the text gives already.
///
/// # Arguments
///
/// * `id` - The id of the part.
/// * `node` - What the window tells about it to screen readers.
fn element(id: NodeId, node: &Node) -> Option<Element> {
    if node.role() == Role::TextRun {
        return None;
    }
    let name = node.label().unwrap_or_default().to_owned();
    let number = || node.numeric_value().map(|value| value.to_string());
    let value = node.value().map(str::to_owned).or_else(number);
    let value = value.unwrap_or_default();
    if name.is_empty() && value.is_empty() {
        return None;
    }
    let area = node.bounds()?;
    let [left, top, right, bottom] = [area.x0, area.y0, area.x1, area.y1].map(|it| it as f32);
    let states = [
        (node.is_disabled(), "disabled"),
        (node.is_selected() == Some(true), "selected"),
        (node.toggled() == Some(Toggled::True), "on"),
        (node.toggled() == Some(Toggled::False), "off"),
    ];
    let states = states.into_iter().filter(|(is_so, _)| *is_so);
    Some(Element {
        id,
        role: node.role(),
        name,
        value,
        area: Rect::from_min_max(pos2(left, top), pos2(right, bottom)),
        states: states.map(|(_, state)| state).collect(),
    })
}

/// Whether something comes from the mouse.
///
/// # Arguments
///
/// * `event` - What happened.
fn is_from_mouse(event: &Event) -> bool {
    use Event::{MouseMoved, MouseWheel, PointerButton, PointerGone, PointerMoved};
    matches!(
        event,
        PointerMoved(_) | PointerButton { .. } | PointerGone | MouseMoved(_) | MouseWheel { .. }
    )
}

/// Whether something only releases a key or a button.
///
/// # Arguments
///
/// * `event` - What happened.
fn is_release(event: &Event) -> bool {
    match event {
        Event::PointerButton { pressed, .. } | Event::Key { pressed, .. } => !pressed,
        Event::ModifiersChanged(modifiers) => modifiers.is_none(),
        _ => false,
    }
}

/// The keys that the window knows for those that an AI holds. The control key is the
/// command key on macOS.
///
/// # Arguments
///
/// * `modifiers` - The keys.
fn held(modifiers: &[Modifier]) -> Modifiers {
    let modifiers = modifiers.iter().map(|modifier| match modifier {
        Modifier::Shift => Modifiers::SHIFT,
        Modifier::Alt => Modifiers::ALT,
        Modifier::Control if cfg!(target_os = "macos") => Modifiers::MAC_CMD | Modifiers::COMMAND,
        Modifier::Control => Modifiers::CTRL | Modifiers::COMMAND,
    });
    modifiers.fold(Modifiers::NONE, |all, modifier| all | modifier)
}

/// The mouse goes somewhere.
///
/// # Arguments
///
/// * `place` - Where the mouse is, in the window.
fn moved(place: Pos2) -> Beat {
    Beat::Events(vec![Event::PointerMoved(place)])
}

/// Keys are held from now on, and the others are not.
///
/// # Arguments
///
/// * `modifiers` - The keys.
fn hold(modifiers: Modifiers) -> Beat {
    Beat::Events(vec![Event::ModifiersChanged(modifiers)])
}

/// A button of the mouse is pressed or released.
///
/// # Arguments
///
/// * `pos` - Where the mouse is.
/// * `button` - The button.
/// * `pressed` - Whether it is pressed.
/// * `modifiers` - The keys that are held meanwhile.
fn button_event(pos: Pos2, button: Button, pressed: bool, modifiers: Modifiers) -> Event {
    let button = match button {
        Button::Left => PointerButton::Primary,
        Button::Middle => PointerButton::Middle,
        Button::Right => PointerButton::Secondary,
    };
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

/// Clicks somewhere.
///
/// The clicks are in the same frame, or a slow window would see them apart. A frame
/// goes by before, for what is there to know that the mouse is over it.
///
/// # Arguments
///
/// * `place` - Where the mouse is, in the window.
/// * `button` - The button.
/// * `count` - How many times.
/// * `modifiers` - The keys that are held meanwhile.
fn click(
    place: Pos2,
    button: Button,
    count: u8,
    modifiers: Modifiers,
) -> Result<Vec<Beat>, String> {
    if !(1..=MOST_CLICKS).contains(&count) {
        return Err(format!("`count` must be between 1 and {MOST_CLICKS}"));
    }
    let event = |pressed| button_event(place, button, pressed, modifiers);
    let clicks = (0..count).flat_map(|_| [event(true), event(false)]);
    Ok(vec![
        hold(modifiers),
        moved(place),
        Beat::Events(clicks.collect()),
        hold(Modifiers::NONE),
    ])
}

/// Drags something somewhere else.
///
/// A frame goes by before the end, for what is below to know that something is over it.
///
/// # Arguments
///
/// * `from` - Where it is.
/// * `to` - Where it goes.
/// * `button` - The button.
/// * `modifiers` - The keys that are held meanwhile.
fn drag([from, to]: [Pos2; 2], button: Button, modifiers: Modifiers) -> Vec<Beat> {
    let event =
        |place, pressed| Beat::Events(vec![button_event(place, button, pressed, modifiers)]);
    let steps = (1..=DRAG_STEPS).map(|step| from.lerp(to, step as f32 / DRAG_STEPS as f32));
    let mut beats = vec![hold(modifiers), moved(from), event(from, true)];
    beats.extend(steps.map(moved));
    beats.extend([moved(to), event(to, false), hold(Modifiers::NONE)]);
    beats
}

/// Turns the wheel of the mouse.
///
/// # Arguments
///
/// * `place` - Where the mouse is, in the window.
/// * `lines` - How far, as lines of a text. Below 0, it goes down.
/// * `modifiers` - The keys that are held meanwhile.
fn scroll(place: Pos2, lines: f32, modifiers: Modifiers) -> Result<Vec<Beat>, String> {
    if !(-MOST_LINES..=MOST_LINES).contains(&lines) {
        return Err(format!(
            "`lines` must be between -{MOST_LINES} and {MOST_LINES}"
        ));
    }
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: Vec2::new(0.0, lines),
        modifiers,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
    };
    Ok(vec![
        hold(modifiers),
        moved(place),
        Beat::Events(vec![wheel]),
        hold(Modifiers::NONE),
    ])
}

/// Presses keys together, and releases them.
///
/// # Arguments
///
/// * `keys` - Their names.
/// * `modifiers` - The keys that are held meanwhile.
/// * `time` - How long they are held.
fn press(keys: &[String], modifiers: Modifiers, time: Duration) -> Result<Vec<Beat>, String> {
    let keys = keys.iter().map(|name| {
        let key = Key::from_name(name);
        key.ok_or_else(|| format!("no key is called `{name}`"))
    });
    let keys = keys.collect::<Result<Vec<_>, _>>()?;
    let all = |pressed| {
        let keys = keys.iter().copied();
        let events = keys.filter_map(|key| key_event(key, pressed, modifiers));
        Beat::Events(events.collect())
    };
    let mut beats = vec![hold(modifiers), all(true)];
    beats.extend((!time.is_zero()).then_some(Beat::Hold(time)));
    beats.extend([all(false), hold(Modifiers::NONE)]);
    Ok(beats)
}

/// A key is pressed or released. The system makes something else of the shortcuts to
/// copy and cut.
///
/// # Arguments
///
/// * `key` - The key.
/// * `pressed` - Whether it is pressed.
/// * `modifiers` - The keys that are held meanwhile.
fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Option<Event> {
    match key {
        Key::C if modifiers.command_only() => pressed.then_some(Event::Copy),
        Key::X if modifiers.command_only() => pressed.then_some(Event::Cut),
        key => Some(Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }),
    }
}
