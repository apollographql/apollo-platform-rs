//! The facts about each schema node that decide how the secret walk treats it, computed once per
//! schema in a single pass.
//!
//! Each fact asks whether something reaches a secret. The pass records those questions as nodes of
//! a graph, with an edge from a question to every question its answer depends on, and marks the
//! questions answered directly: a schema marked secret, a reference that cannot be resolved, a
//! scope that cannot be entered. A question is answered yes exactly when some path leads from it
//! to such a mark, so marking backwards from the marks answers every question at once. Recursive
//! schemas are cycles in this graph, and they need no special handling: no answer is read while
//! it is still being computed, as it would be in a depth-first search that stops at a node it is
//! already expanding.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use referencing::Uri;
use serde_json::Value;

use super::keywords;
use super::keywords::Keyword;
use crate::schema_ref::DynamicAnchors;
use crate::schema_ref::Resolver;
use crate::schema_ref::dynamic_targets;
use crate::schema_ref::follow_ref_once;

pub(super) type NodeKey = (usize, Arc<Uri<String>>);

/// The key a schema node's facts are stored under: its address together with the base URI it is
/// read under, because a relative `$ref` beneath it resolves against that base.
pub(super) fn node_key(resolver: &Resolver<'_>, schema: &Value) -> NodeKey {
    (std::ptr::from_ref(schema) as usize, resolver.base_uri())
}

/// What decides how the walk treats one schema node, for any document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NodeFacts {
    /// The node describes a container and holds a secret somewhere beneath it.
    pub(super) container_holds_secret: bool,
    /// One of the node's unfollowed keywords can reach a secret mark.
    pub(super) unfollowed_reaches_secret: bool,
}

/// [`NodeFacts`] for every schema node the document walk can reach.
pub(crate) struct SecretSubtrees(HashMap<NodeKey, NodeFacts>);

impl SecretSubtrees {
    /// Classify every schema node reachable from `resolver`'s root, through every followed
    /// keyword, each node of a `$ref` chain and every dynamic reference target.
    pub(crate) fn new(resolver: &Resolver<'_>, anchors: &DynamicAnchors) -> Self {
        let mut graph = Graph {
            anchors,
            questions: HashMap::new(),
            answers: Vec::new(),
            askers: Vec::new(),
            pending: Vec::new(),
            nodes: Vec::new(),
        };
        // The root's own chain is asked about by nothing; this question only anchors it.
        let root = graph.question();
        graph.apply(root, resolver, crate::schema_ref::root(resolver));
        while let Some((question, expansion)) = graph.pending.pop() {
            graph.expand(question, expansion);
        }
        graph.propagate();

        let Graph { nodes, answers, .. } = graph;
        Self(
            nodes
                .into_iter()
                .map(|node| {
                    let facts = NodeFacts {
                        container_holds_secret: node.is_container && answers[node.applies],
                        unfollowed_reaches_secret: node
                            .unfollowed
                            .is_some_and(|unfollowed| answers[unfollowed]),
                    };
                    (node.key, facts)
                })
                .collect(),
        )
    }

    pub(super) fn get(&self, resolver: &Resolver<'_>, schema: &Value) -> Option<NodeFacts> {
        self.0.get(&node_key(resolver, schema)).copied()
    }
}

/// A question about one schema object that more than one place can ask, identified by
/// [`node_key`].
#[derive(PartialEq, Eq, Hash)]
enum Question {
    /// Whether this node, or anything it applies, is secret. A node of a `$ref` chain also
    /// applies the rest of the chain after it.
    Applies(NodeKey),
    /// Whether an object found beneath an unfollowed keyword can reach a secret mark. Its
    /// structure is unknown, so every object in it may be a schema.
    Mentions(NodeKey),
}

/// A question whose dependencies are still to be recorded.
enum Expansion<'a> {
    Applies(Resolver<'a>, &'a Value),
    Mentions(Resolver<'a>, &'a Value),
}

/// A schema node's two facts, as questions in the graph.
struct Node {
    key: NodeKey,
    is_container: bool,
    applies: usize,
    /// Whether one of the node's unfollowed keywords can reach a secret mark. A node without
    /// unfollowed keywords has no such question.
    unfollowed: Option<usize>,
}

struct Graph<'s, 'a> {
    anchors: &'s DynamicAnchors,
    questions: HashMap<Question, usize>,
    /// Whether each question reaches a secret. Before [`Graph::propagate`], only the questions
    /// answered directly.
    answers: Vec<bool>,
    /// The questions whose answer depends on each question.
    askers: Vec<Vec<usize>>,
    pending: Vec<(usize, Expansion<'a>)>,
    nodes: Vec<Node>,
}

impl<'a> Graph<'_, 'a> {
    fn question(&mut self) -> usize {
        self.answers.push(false);
        self.askers.push(Vec::new());
        self.answers.len() - 1
    }

    /// The index of `question`, and whether it is new. A new question is queued for expansion.
    fn ask(&mut self, question: Question, expansion: Expansion<'a>) -> (usize, bool) {
        if let Some(&index) = self.questions.get(&question) {
            return (index, false);
        }
        let index = self.question();
        self.questions.insert(question, index);
        self.pending.push((index, expansion));
        (index, true)
    }

    fn depends(&mut self, asker: usize, on: usize) {
        self.askers[on].push(asker);
    }

    /// Record that `asker` depends on everything `schema` applies, read with `resolver` the way
    /// the walk reads it: as a `$ref` chain whose every node applies. Each node of the chain
    /// depends on the next, and the chain is followed only up to the first node already asked
    /// about, whose rest is already linked, so each reference is followed once per schema. A
    /// chain that cannot be followed, or that revisits a node, answers its last node directly.
    fn apply(&mut self, asker: usize, resolver: &Resolver<'a>, mut schema: &'a Value) {
        let mut previous = asker;
        let mut resolver = resolver.clone();
        let mut chain = HashSet::new();
        loop {
            let Ok(entered) = resolver.at(schema) else {
                self.answers[previous] = true;
                return;
            };
            resolver = entered;
            if !chain.insert(std::ptr::from_ref(schema)) {
                self.answers[previous] = true;
                return;
            }
            let question = Question::Applies(node_key(&resolver, schema));
            let (index, new) = self.ask(question, Expansion::Applies(resolver.clone(), schema));
            self.depends(previous, index);
            if !new {
                return;
            }
            previous = index;
            match follow_ref_once(&mut resolver, schema) {
                Ok(Some(target)) => schema = target,
                Ok(None) => return,
                Err(_) => {
                    self.answers[previous] = true;
                    return;
                }
            }
        }
    }

    /// Record that `asker` depends on what `value`, found beneath an unfollowed keyword, can
    /// reach.
    fn mention(&mut self, asker: usize, resolver: &Resolver<'a>, value: &'a Value) {
        match value {
            Value::Object(_) => {
                let Ok(resolver) = resolver.at(value) else {
                    self.answers[asker] = true;
                    return;
                };
                let (index, _) = self.ask(
                    Question::Mentions(node_key(&resolver, value)),
                    Expansion::Mentions(resolver, value),
                );
                self.depends(asker, index);
            }
            Value::Array(elements) => {
                for element in elements {
                    self.mention(asker, resolver, element);
                }
            }
            _ => {}
        }
    }

    fn expand(&mut self, question: usize, expansion: Expansion<'a>) {
        match expansion {
            Expansion::Applies(resolver, schema) => {
                if keywords::is_marked(schema) {
                    self.answers[question] = true;
                }
                for subschema in
                    keywords::subschemas_of(schema, &[Keyword::Members, Keyword::InPlace])
                {
                    self.apply(question, &resolver, subschema);
                }
                match dynamic_targets(&resolver, schema, self.anchors) {
                    Ok(targets) => {
                        for (resolver, target) in &targets {
                            self.apply(question, resolver, target);
                        }
                    }
                    Err(_) => self.answers[question] = true,
                }
                let mut unfollowed = None;
                for (keyword, value) in schema.as_object().into_iter().flatten() {
                    if keywords::classify(keyword, value) == Keyword::Unfollowed {
                        let asker = *unfollowed.get_or_insert_with(|| self.question());
                        self.mention(asker, &resolver, value);
                    }
                }
                if let Some(unfollowed) = unfollowed {
                    self.depends(question, unfollowed);
                }
                self.nodes.push(Node {
                    key: node_key(&resolver, schema),
                    is_container: super::container_shapes(schema) != (false, false),
                    applies: question,
                    unfollowed,
                });
            }
            Expansion::Mentions(resolver, value) => {
                if keywords::is_marked(value) {
                    self.answers[question] = true;
                }
                if keywords::has_reference(value) {
                    self.apply(question, &resolver, value);
                }
                for member in value
                    .as_object()
                    .into_iter()
                    .flat_map(|entries| entries.values())
                {
                    self.mention(question, &resolver, member);
                }
            }
        }
    }

    /// Mark every question with a path to a direct answer.
    fn propagate(&mut self) {
        let mut reached: Vec<usize> = (0..self.answers.len())
            .filter(|&index| self.answers[index])
            .collect();
        while let Some(index) = reached.pop() {
            for &asker in &self.askers[index] {
                if !self.answers[asker] {
                    self.answers[asker] = true;
                    reached.push(asker);
                }
            }
        }
    }
}
