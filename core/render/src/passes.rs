//! What each node of a pipeline drew.

use render_api::{DrawCounts, PassStats};

/// Adds up the iterations of each node. The nodes stay in the order of their first pass.
///
/// # Arguments
///
/// * `passes` - Node of each pass, with what it drew.
pub fn by_node<'a>(passes: impl Iterator<Item = (&'a str, &'a DrawCounts)>) -> Vec<PassStats> {
    let mut nodes: Vec<PassStats> = Vec::new();
    for (node, counts) in passes {
        match nodes.iter_mut().find(|known| known.node == node) {
            Some(known) => {
                known.calls += counts.calls();
                known.triangles += counts.triangles();
            }
            None => nodes.push(PassStats {
                node: node.to_owned(),
                calls: counts.calls(),
                triangles: counts.triangles(),
                time: None,
            }),
        }
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterations_of_a_node_are_added() {
        let counts = [10, 20, 30].map(|triangles| {
            let counts = DrawCounts::default();
            counts.add(triangles);
            counts
        });
        let nodes = by_node(["scene", "blur", "blur"].into_iter().zip(&counts));
        let nodes = nodes.iter().map(|it| (&*it.node, it.calls, it.triangles));
        assert_eq!(
            nodes.collect::<Vec<_>>(),
            [("scene", 1, 10), ("blur", 2, 50)]
        );
    }
}
