//! Commit graph lanes: which columns each row draws and connects.
//!
//! Feed commits newest first, parents after children (`--topo-order`).
//! The [`GraphState`] carries the open lanes between pages.

/// What an edge does inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    /// A line that passes through the row without touching the commit.
    Through,
    /// From the top of the row (column `from`) into the commit dot.
    In,
    /// From the commit dot down to the bottom of the row (column `to`).
    Out,
}

/// One line segment of the graph in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphEdge {
    /// Segment role.
    pub kind: EdgeKind,
    /// Column at the top (for `Out` it is the commit column).
    pub from: usize,
    /// Column at the bottom (for `In` it is the commit column).
    pub to: usize,
    /// Stable colour id of the lane; the UI picks `color % palette`.
    pub color: usize,
}

/// Graph data of one commit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    /// Column of the commit dot.
    pub column: usize,
    /// Colour id of the commit's lane.
    pub color: usize,
    /// Columns this row needs (to size the graph area).
    pub columns: usize,
    /// Segments to draw.
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Lane {
    hash: String,
    color: usize,
}

/// Open lanes after the last processed commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphState {
    lanes: Vec<Option<Lane>>,
    next_color: usize,
}

impl GraphState {
    fn free_slot(&mut self) -> usize {
        match self.lanes.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                self.lanes.push(None);
                self.lanes.len() - 1
            }
        }
    }

    fn new_color(&mut self) -> usize {
        self.next_color += 1;
        self.next_color - 1
    }

    /// Processes the next commit and returns the row to draw.
    pub fn advance(&mut self, hash: &str, parents: &[String]) -> GraphRow {
        let matches: Vec<usize> = (0..self.lanes.len())
            .filter(|&i| self.lanes[i].as_ref().is_some_and(|l| l.hash == hash))
            .collect();
        let (column, color) = match matches.first() {
            Some(&c) => (c, self.lanes[c].as_ref().map_or(0, |l| l.color)),
            None => {
                let c = self.free_slot();
                (c, self.new_color())
            }
        };
        let mut columns = self.lanes.len().max(column + 1);
        let mut edges = self.top_edges(&matches, column);
        for &m in &matches {
            self.lanes[m] = None;
        }
        for (n, parent) in parents.iter().enumerate() {
            let target = self.place_parent(parent, n == 0, column, color);
            edges.push(GraphEdge {
                kind: EdgeKind::Out,
                from: column,
                to: target.0,
                color: target.1,
            });
            columns = columns.max(self.lanes.len());
        }
        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }
        GraphRow {
            column,
            color,
            columns,
            edges,
        }
    }

    fn top_edges(&self, matches: &[usize], column: usize) -> Vec<GraphEdge> {
        let mut edges = Vec::new();
        for (i, lane) in self.lanes.iter().enumerate() {
            let Some(lane) = lane else { continue };
            let (kind, to) = if matches.contains(&i) {
                (EdgeKind::In, column)
            } else {
                (EdgeKind::Through, i)
            };
            edges.push(GraphEdge {
                kind,
                from: i,
                to,
                color: lane.color,
            });
        }
        edges
    }

    /// Finds or opens the lane waiting for `parent`; returns column+colour.
    fn place_parent(
        &mut self,
        parent: &str,
        first: bool,
        column: usize,
        color: usize,
    ) -> (usize, usize) {
        let existing = self
            .lanes
            .iter()
            .position(|l| l.as_ref().is_some_and(|l| l.hash == parent));
        if let Some(j) = existing {
            let c = self.lanes[j].as_ref().map_or(color, |l| l.color);
            return (j, c);
        }
        let (slot, lane_color) = if first {
            (column, color)
        } else {
            (self.free_slot(), self.new_color())
        };
        if slot >= self.lanes.len() {
            self.lanes.resize(slot + 1, None);
        }
        self.lanes[slot] = Some(Lane {
            hash: parent.to_string(),
            color: lane_color,
        });
        (slot, lane_color)
    }
}
