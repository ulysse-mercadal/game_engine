use super::{duration, has, some_or};
use ai_link::{Button, Call, Modifier, Target};
use editor_api::egui::accesskit::{Node, NodeId, Role, Toggled};
use editor_api::egui::{
    Context, Event, FullOutput, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Plugin,
    PointerButton, Pos2, RawInput, TouchPhase, Vec2, pos2,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The longest that keys are held, in seconds.
const LONGEST_HOLD: f32 = 10.0;
/// A drag goes through this many points, since what is on the way can react.
const DRAG_STEPS: usize = 8;
const MOST_CLICKS: u8 = 3;

/// Moves the mouse and presses the keys in place of the user, and knows what the window shows.
#[derive(Default)]
pub struct Hands {
    left: VecDeque<Beat>,
    /// What the last frame showed, in the order of the window.
    elements: Vec<Element>,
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
    center: Pos2,
    /// Such as `selected`.
    states: Vec<&'static str>,
}

impl Plugin for Hands {
    fn debug_name(&self) -> &'static str {
        "assistant hands"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(beat) = self.left.pop_front() else {
            return;
        };
        // The window may be behind the one of the AI, and the user may move the mouse.
        input.focused = true;
        input.events.retain(|event| !is_from_mouse(event));
        match beat {
            Beat::Events(events) => input.events.extend(events),
            Beat::Hold(time) => self.left.push_front(Beat::Until(Instant::now() + time)),
            Beat::Until(end) if Instant::now() < end => self.left.push_front(Beat::Until(end)),
            Beat::Until(_) => {}
        }
        ctx.request_repaint();
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        if let Some(update) = &output.platform_output.accesskit_update {
            let elements = update.nodes.iter();
            self.elements = elements
                .filter_map(|(id, node)| element(*id, node))
                .collect();
        }
    }
}

impl Hands {
    /// Does what a call asks during the next frames.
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
            } => scroll(self.place(target)?, *lines, held(modifiers)),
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

    pub fn is_done(&self) -> bool {
        self.left.is_empty()
    }

    /// Gives the mouse and the keyboard back to the user, with nothing held.
    pub fn stop(&mut self) {
        // What was pressed is released at the end.
        let releases = self.left.drain(..).filter_map(|beat| match beat {
            Beat::Events(events) => Some(events),
            _ => None,
        });
        let releases = releases.flatten().filter(is_release).collect();
        self.left = VecDeque::from([Beat::Events(releases)]);
    }

    /// What the window shows, one element on each line.
    pub fn describe(&self, search: Option<&str>) -> String {
        let wanted = |it: &&Element| has(&it.name, search) || has(&it.value, search);
        let lines = self.elements.iter().filter(wanted).map(Element::describe);
        some_or(lines.collect(), "nothing in the window has this text")
    }

    fn place(&self, target: &Target) -> Result<Pos2, String> {
        match target {
            Target::Point { x, y } if x.is_finite() && y.is_finite() => Ok(pos2(*x, *y)),
            Target::Point { .. } => Err("a point needs numbers".to_owned()),
            Target::Element { element: id } => {
                let found = self.elements.iter().find(|it| it.id.0.to_string() == *id);
                let error = || format!("`{id}` is not in the window anymore, see read_window");
                found.map(|it| it.center).ok_or_else(error)
            }
        }
    }
}

impl Element {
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
        let Pos2 { x, y } = self.center;
        format!(
            "{} {role:?} {name:?}{value} at {x:.0},{y:.0}{states}\n",
            id.0
        )
    }
}

/// `None` for what says nothing, such as a frame around others.
fn element(id: NodeId, node: &Node) -> Option<Element> {
    let name = node.label().unwrap_or_default().to_owned();
    let number = || node.numeric_value().map(|value| value.to_string());
    let value = node.value().map(str::to_owned).or_else(number);
    let value = value.unwrap_or_default();
    if name.is_empty() && value.is_empty() {
        return None;
    }
    let area = node.bounds()?;
    let center = [(area.x0 + area.x1) / 2.0, (area.y0 + area.y1) / 2.0];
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
        center: center.map(|it| it as f32).into(),
        states: states.map(|(_, state)| state).collect(),
    })
}

fn is_from_mouse(event: &Event) -> bool {
    use Event::{MouseMoved, MouseWheel, PointerButton, PointerGone, PointerMoved};
    matches!(
        event,
        PointerMoved(_) | PointerButton { .. } | PointerGone | MouseMoved(_) | MouseWheel { .. }
    )
}

fn is_release(event: &Event) -> bool {
    match event {
        Event::PointerButton { pressed, .. } | Event::Key { pressed, .. } => !pressed,
        Event::ModifiersChanged(modifiers) => modifiers.is_none(),
        _ => false,
    }
}

fn held(modifiers: &[Modifier]) -> Modifiers {
    let modifiers = modifiers.iter().map(|modifier| match modifier {
        Modifier::Shift => Modifiers::SHIFT,
        Modifier::Alt => Modifiers::ALT,
        Modifier::Control if cfg!(target_os = "macos") => Modifiers::MAC_CMD | Modifiers::COMMAND,
        Modifier::Control => Modifiers::CTRL | Modifiers::COMMAND,
    });
    modifiers.fold(Modifiers::NONE, |all, modifier| all | modifier)
}

fn moved(place: Pos2) -> Beat {
    Beat::Events(vec![Event::PointerMoved(place)])
}

fn hold(modifiers: Modifiers) -> Beat {
    Beat::Events(vec![Event::ModifiersChanged(modifiers)])
}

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
    // Several clicks are in the same frame, or a slow window would see them apart.
    let clicks = (0..count).flat_map(|_| [event(true), event(false)]);
    Ok(vec![
        hold(modifiers),
        // What is there needs a frame to know that the mouse is over it.
        moved(place),
        Beat::Events(clicks.collect()),
        hold(Modifiers::NONE),
    ])
}

fn drag([from, to]: [Pos2; 2], button: Button, modifiers: Modifiers) -> Vec<Beat> {
    let event =
        |place, pressed| Beat::Events(vec![button_event(place, button, pressed, modifiers)]);
    let steps = (1..=DRAG_STEPS).map(|step| from.lerp(to, step as f32 / DRAG_STEPS as f32));
    let mut beats = vec![hold(modifiers), moved(from), event(from, true)];
    beats.extend(steps.map(moved));
    // What is below needs a frame to know that something is over it.
    beats.extend([moved(to), event(to, false), hold(Modifiers::NONE)]);
    beats
}

fn scroll(place: Pos2, lines: f32, modifiers: Modifiers) -> Vec<Beat> {
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: Vec2::new(0.0, lines),
        modifiers,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
    };
    vec![
        hold(modifiers),
        moved(place),
        Beat::Events(vec![wheel]),
        hold(Modifiers::NONE),
    ]
}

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

/// The system makes something else of the shortcuts to copy and cut.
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
