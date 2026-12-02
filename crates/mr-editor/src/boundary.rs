//! What feeds a graph's input nodes, found by type: the viewpoint flown, the size of the tile
//! its frames are shown in, the worlds.
use mr_core::{Graph, InputValue, Library};
use mr_parts::{Dimensions, Feeder, Viewpoint, flown, flown::{Given, Pose}};

/// The feeds of one program's input nodes.
pub struct Boundary {
    given: Given,
    steered: Vec<(String, Viewpoint)>,
    sizes: Vec<(String, Dimensions)>,
    feeder: Feeder,
    /// Whether the worlds' first values were given.
    fed: bool,
}

/// `graph` with only the input nodes something reads: its program has no other.
fn read(graph: &Graph) -> Graph {
    let reads = |name: &str| graph.edges.iter().any(|e| e.from.node == name) || graph.outputs.iter().any(|(_, e)| e.node == name);
    Graph { inputs: graph.inputs.iter().filter(|i| reads(&i.name)).cloned().collect(), ..Graph::default() }
}

impl Boundary {
    /// Of the input nodes of `graph`; why its inputs cannot be given values, if they cannot
    /// (its compilation then gives the reasons too).
    pub fn of(graph: &Graph, lib: &Library) -> Result<Boundary, String> {
        let graph = read(graph);
        let inputs = mr_parts::inputs_of(&graph);
        Ok(Boundary {
            given: Given::of(&graph, lib)?,
            steered: flown::steered(&graph, lib),
            sizes: mr_parts::dimensioned(&inputs),
            feeder: Feeder::new(&inputs),
            fed: false,
        })
    }

    /// The values of its next frame: steered by `pose`, of `size`, and the worlds' next values
    /// (held as they are while `held`, once the first were given).
    pub fn values(&mut self, pose: Option<&Pose>, size: Option<[u32; 2]>, held: bool) -> Result<Vec<InputValue>, String> {
        let mut fields = vec![];
        if let Some((eye, target)) = pose.map(Pose::look) {
            fields.extend(self.steered.iter().map(|(name, v)| (name.clone(), v.set(eye, target))));
        }
        if let Some(size) = size {
            fields.extend(self.sizes.iter().map(|(name, d)| (name.clone(), d.set(size))));
        }
        let mut values = self.given.words(fields)?;
        if !(held && self.fed) {
            values.extend(self.feeder.values());
            self.fed = true;
        }
        Ok(values)
    }
}

/// The pose `graph` states: of its first input node a viewpoint steers.
pub fn pose(graph: &Graph, lib: &Library) -> Option<Pose> {
    let (name, steer) = flown::steered(graph, lib).into_iter().next()?;
    Pose::of(graph, lib, &name, &steer).ok()
}
