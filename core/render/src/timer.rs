//! Measures the time that the card takes for each pass.

use render_api::PassTime;
use render_api::wgpu::{
    Adapter, Buffer, BufferAsyncError, BufferDescriptor, BufferUsages, CommandBuffer,
    CommandEncoder, CommandEncoderDescriptor, Device, DownlevelFlags, Features, MapMode,
    QUERY_SET_MAX_QUERIES, QUERY_SIZE, QuerySet, QuerySetDescriptor, QueryType, Queue,
};
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Frames measured at the same time. The card answers after two or three.
const ROUNDS: usize = 4;
/// A card that is that slow is stopped by its driver, so the date must be wrong.
const LONGEST_PASS: Duration = Duration::from_secs(10);
/// Share of the latest frame in the average.
const AVERAGE_WEIGHT: f64 = 0.1;

pub struct Timer {
    device: Device,
    /// Nanoseconds in a unit of the clock of the card.
    period: f64,
    /// Frames that the card is drawing, the oldest first.
    waiting: Vec<Waiting>,
    /// To use again.
    free: Vec<Queries>,
    times: BTreeMap<String, PassTime>,
}

/// Dates around each pass, on the card.
struct Queries {
    set: QuerySet,
    /// Where the card writes them, because it cannot in a buffer that we read.
    resolved: Buffer,
    read: Buffer,
    /// How many passes there is room for.
    passes: u32,
}

struct Waiting {
    queries: Queries,
    /// The node of each pass.
    nodes: Vec<String>,
    mapped: Receiver<Result<(), BufferAsyncError>>,
}

/// The measure of a frame that is being recorded.
pub struct Round {
    queries: Queries,
    nodes: Vec<String>,
}

impl Timer {
    /// `None` if the card cannot tell the time between two passes, such as those of Apple,
    /// or if it would have to stop for that, with an old OpenGL.
    ///
    /// # Arguments
    ///
    /// * `adapter` - The card.
    /// * `device` - The device, which must have been opened from `adapter`.
    /// * `queue` - Where to send the commands.
    pub fn new(adapter: &Adapter, device: &Device, queue: &Queue) -> Option<Self> {
        let needed = Features::TIMESTAMP_QUERY | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let flags = adapter.get_downlevel_capabilities().flags;
        let can_measure = device.features().contains(needed)
            && flags.contains(DownlevelFlags::NONBLOCKING_QUERY_RESOLVE);
        can_measure.then(|| Self {
            device: device.clone(),
            period: f64::from(queue.get_timestamp_period()),
            waiting: Vec::new(),
            free: Vec::new(),
            times: BTreeMap::new(),
        })
    }

    /// Time that a node takes, with all its iterations. `None` if it was not measured.
    ///
    /// # Arguments
    ///
    /// * `node` - Name of the node.
    pub fn time(&self, node: &str) -> Option<PassTime> {
        self.times.get(node).copied()
    }

    /// Starts to measure a frame. `None` if the card is too late, or if there is no
    /// pass or too many: the frame is then not measured.
    ///
    /// # Arguments
    ///
    /// * `nodes` - Node of each pass.
    pub fn start(&mut self, nodes: Vec<String>) -> Option<Round> {
        self.receive();
        let passes = nodes.len() as u32;
        let fits = (1..=QUERY_SET_MAX_QUERIES / 2).contains(&passes);
        if !fits || self.waiting.len() >= ROUNDS {
            return None;
        }
        self.free.retain(|queries| queries.passes == passes);
        let queries = self.free.pop();
        let queries = queries.unwrap_or_else(|| Queries::new(&self.device, passes));
        Some(Round { queries, nodes })
    }

    /// The commands that copy the dates, to submit after every pass.
    ///
    /// # Arguments
    ///
    /// * `round` - The frame.
    pub fn commands(&self, round: &Round) -> CommandBuffer {
        let label = Some("pass times");
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor { label });
        let Queries {
            set,
            resolved,
            read,
            passes,
        } = &round.queries;
        encoder.resolve_query_set(set, 0..passes * 2, resolved, 0);
        encoder.copy_buffer_to_buffer(resolved, 0, read, 0, resolved.size());
        encoder.finish()
    }

    /// Reads the dates once the card has them. The commands must have been submitted.
    /// The dates are lost, without an error, if the timer is dropped before.
    ///
    /// # Arguments
    ///
    /// * `round` - The frame.
    pub fn finish(&mut self, round: Round) {
        let Round { queries, nodes } = round;
        let (sender, mapped) = channel();
        queries.read.map_async(MapMode::Read, .., move |result| {
            _ = sender.send(result);
        });
        self.waiting.push(Waiting {
            queries,
            nodes,
            mapped,
        });
    }

    /// Reads what came since the last frame. A frame that cannot be read is only a
    /// missing measure.
    fn receive(&mut self) {
        while let Some(first) = self.waiting.first() {
            let result = first.mapped.try_recv();
            if result == Err(TryRecvError::Empty) {
                return;
            }
            let Waiting { queries, nodes, .. } = self.waiting.remove(0);
            if result != Ok(Ok(())) {
                continue;
            }
            let Some(dates) = queries.dates() else {
                continue;
            };
            if let Some(times) = times(&nodes, &dates, self.period) {
                self.times = average(&self.times, &times);
            }
            self.free.push(queries);
        }
    }
}

impl Queries {
    /// Creates what holds the dates of a frame.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `passes` - How many passes the frame has.
    fn new(device: &Device, passes: u32) -> Self {
        let label = Some("pass times");
        let count = passes * 2;
        let buffer = |usage| {
            device.create_buffer(&BufferDescriptor {
                label,
                size: u64::from(count * QUERY_SIZE),
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&QuerySetDescriptor {
                label,
                ty: QueryType::Timestamp,
                count,
            }),
            resolved: buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            read: buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ),
            passes,
        }
    }

    /// The start and the end of each pass, once the buffer is mapped.
    fn dates(&self) -> Option<Vec<[u64; 2]>> {
        let bytes = self.read.get_mapped_range(..).ok()?;
        let date = |bytes: &[u8]| u64::from_ne_bytes(bytes.try_into().expect("eight bytes"));
        let (dates, _) = bytes.as_chunks::<16>();
        let dates = dates.iter().map(|pass| [&pass[..8], &pass[8..]].map(date));
        let dates = dates.collect();
        drop(bytes);
        self.read.unmap();
        Some(dates)
    }
}

impl Round {
    /// Starts to measure a pass. To call before its commands.
    ///
    /// # Arguments
    ///
    /// * `encoder` - Where the commands go.
    /// * `pass` - Place of the pass in the frame.
    pub fn enter(&self, encoder: &mut CommandEncoder, pass: usize) {
        encoder.write_timestamp(&self.queries.set, pass as u32 * 2);
    }

    /// Stops measuring a pass. To call after its commands.
    ///
    /// # Arguments
    ///
    /// * `encoder` - Where the commands go.
    /// * `pass` - Place of the pass in the frame.
    pub fn leave(&self, encoder: &mut CommandEncoder, pass: usize) {
        encoder.write_timestamp(&self.queries.set, pass as u32 * 2 + 1);
    }
}

/// Time of each node, from the dates around its passes. `None` if a date is wrong, for example
/// because the card reset its clock.
///
/// # Arguments
///
/// * `nodes` - Node of each pass.
/// * `dates` - When each pass started and ended.
/// * `period` - Length of a unit of the dates, in nanoseconds.
fn times(nodes: &[String], dates: &[[u64; 2]], period: f64) -> Option<BTreeMap<String, Duration>> {
    let mut times = BTreeMap::new();
    for (node, [start, end]) in nodes.iter().zip(dates) {
        let time = end.checked_sub(*start)? as f64 * period;
        let time = Duration::from_nanos(time as u64);
        if time > LONGEST_PASS {
            return None;
        }
        *times.entry(node.clone()).or_default() += time;
    }
    Some(times)
}

/// Mixes the new times with the average of the old ones. Nodes that are not drawn anymore
/// are forgotten.
///
/// # Arguments
///
/// * `old` - The times so far.
/// * `new` - The times of the last frame.
fn average(
    old: &BTreeMap<String, PassTime>,
    new: &BTreeMap<String, Duration>,
) -> BTreeMap<String, PassTime> {
    let average = |node: &str, last: Duration| match old.get(node) {
        Some(old) => old.average.mul_f64(1.0 - AVERAGE_WEIGHT) + last.mul_f64(AVERAGE_WEIGHT),
        None => last,
    };
    let times = new.iter().map(|(node, last)| {
        let average = average(node, *last);
        (
            node.clone(),
            PassTime {
                last: *last,
                average,
            },
        )
    });
    times.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names of nodes.
    ///
    /// # Arguments
    ///
    /// * `names` - The names.
    fn nodes(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn iterations_of_a_node_are_added() {
        let dates = [[0, 10], [10, 15], [20, 50]];
        let times = times(&nodes(&["blur", "blur", "main"]), &dates, 2.0).unwrap();
        assert_eq!(times["blur"], Duration::from_nanos(30));
        assert_eq!(times["main"], Duration::from_nanos(60));
    }

    #[test]
    fn wrong_dates_give_no_time() {
        for dates in [[10, 4], [10, u64::MAX]] {
            assert_eq!(times(&nodes(&["main"]), &[dates], 1.0), None);
        }
    }

    #[test]
    fn the_average_moves_slowly_and_forgets_missing_nodes() {
        let time = |last| PassTime {
            last: Duration::from_nanos(last),
            average: Duration::from_nanos(last),
        };
        let old = BTreeMap::from([("main".into(), time(1000)), ("gone".into(), time(5))]);
        let new = BTreeMap::from([("main".to_owned(), Duration::from_nanos(2000))]);
        let averages = average(&old, &new);
        assert_eq!(averages.len(), 1);
        assert_eq!(averages["main"].last, Duration::from_nanos(2000));
        assert_eq!(averages["main"].average, Duration::from_nanos(1100));
    }
}
