use crate::graph::Graph;

const MAX_UNDO: usize = 200;

/// A graph plus its undo history. History holds whole-graph snapshots: graphs are small
/// (kilobytes) and this cannot drift out of sync the way inverse commands can.
#[derive(Default)]
pub struct Document {
    pub graph: Graph,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    /// Coalesces a slider drag into one undo step.
    open_merge_key: Option<String>,
}

impl Document {
    pub fn new(graph: Graph) -> Self {
        Document { graph, ..Default::default() }
    }

    /// Run an edit as one undo step. The edit is dropped from history if it changed nothing
    /// or returned an error (the graph is restored in the error case).
    pub fn edit<T, E>(&mut self, f: impl FnOnce(&mut Graph) -> Result<T, E>) -> Result<T, E> {
        self.open_merge_key = None;
        let before = self.graph.clone();
        match f(&mut self.graph) {
            Ok(v) => {
                if self.graph != before {
                    self.push_undo(before);
                }
                Ok(v)
            }
            Err(e) => {
                self.graph = before;
                Err(e)
            }
        }
    }

    /// Like `edit`, but consecutive calls with the same key merge into one undo step.
    pub fn edit_merged(&mut self, key: &str, f: impl FnOnce(&mut Graph)) {
        let before = self.graph.clone();
        f(&mut self.graph);
        if self.graph == before {
            return;
        }
        if self.open_merge_key.as_deref() != Some(key) {
            self.push_undo(before);
            self.open_merge_key = Some(key.to_string());
        }
    }

    /// Ends the current merge, e.g. when a slider is released.
    pub fn end_merge(&mut self) {
        self.open_merge_key = None;
    }

    fn push_undo(&mut self, snapshot: Graph) {
        self.undo.push(snapshot);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        self.open_merge_key = None;
        match self.undo.pop() {
            Some(g) => {
                self.redo.push(std::mem::replace(&mut self.graph, g));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        self.open_merge_key = None;
        match self.redo.pop() {
            Some(g) => {
                self.undo.push(std::mem::replace(&mut self.graph, g));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
