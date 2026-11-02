use std::collections::HashMap;

use saphyr::{MarkedYamlOwned, YamlLoader};
use saphyr_parser::{Event, Marker, Parser, ScanError, Span, SpannedEventReceiver};

#[derive(Debug, PartialEq)]
pub(super) struct Alias {
    pub(super) span: Span,
    pub(super) anchor: Span,
}

/// `yaml_serde` refuses a document whose aliases expand more than this many times its own events.
const REPETITION_LIMIT: usize = 100;

pub(super) fn load(source: &str) -> Result<(Vec<MarkedYamlOwned>, Vec<Alias>), ScanError> {
    let mut receiver = AliasReceiver::default();
    Parser::new_from_str(source).load(&mut receiver, true)?;
    // The loader copies the anchored node at every alias, so a document only reaches it once its
    // expansion is known to be within the limit.
    receiver.repetitions.check()?;
    let mut loader = YamlLoader::<MarkedYamlOwned>::default();
    for (event, span) in receiver.events {
        loader.on_event(event, span);
    }
    // The loader stops at a mapping that repeats a key and keeps only the documents before it.
    // Accepting the key would keep only its last value's position, and keeping those documents
    // would leave the rest of the text without positions, so a secret could not be hidden either
    // way. `yaml_serde` reports the repeated key.
    let documents = match loader.error() {
        Some(_) => Vec::new(),
        None => loader.into_documents(),
    };
    Ok((documents, receiver.aliases))
}

#[derive(Default)]
struct AliasReceiver<'input> {
    events: Vec<(Event<'input>, Span)>,
    repetitions: Repetitions,
    anchors: HashMap<usize, Span>,
    collections: Vec<(usize, Marker)>,
    aliases: Vec<Alias>,
    first_document_finished: bool,
}

impl<'input> SpannedEventReceiver<'input> for AliasReceiver<'input> {
    fn on_event(&mut self, event: Event<'input>, span: Span) {
        // The loader replaces an alias's root span with its reference span.
        // Keep its source span before forwarding the same event.
        if !self.first_document_finished {
            match &event {
                Event::Scalar(_, _, id, _) if *id != 0 => {
                    self.anchors.insert(*id, span);
                }
                Event::MappingStart(id, _) | Event::SequenceStart(id, _) => {
                    self.collections.push((*id, span.start));
                }
                Event::MappingEnd | Event::SequenceEnd => {
                    if let Some((id, start)) = self.collections.pop()
                        && id != 0
                    {
                        self.anchors.insert(id, Span::new(start, span.start));
                    }
                }
                Event::Alias(id) => {
                    if let Some(anchor) = self.anchors.get(id) {
                        self.aliases.push(Alias {
                            span,
                            anchor: *anchor,
                        });
                    }
                }
                Event::DocumentEnd => self.first_document_finished = true,
                _ => {}
            }
        }
        self.repetitions.record(&event, span);
        self.events.push((event, span));
    }
}

/// Counts alias expansions as `yaml_serde` does: reading an alias costs one expansion plus every
/// expansion inside the node it refers to.
#[derive(Default)]
struct Repetitions {
    /// Every event except stream and document boundaries, which `yaml_serde` does not count.
    events: usize,
    /// Expansions so far. It saturates, because a count that large is past any document's limit.
    total: usize,
    /// Expansions inside each finished anchored collection.
    anchored: HashMap<usize, usize>,
    /// Each open collection's anchor id, with [`Self::total`] when it started.
    open: Vec<(usize, usize)>,
    /// [`Self::total`] after each alias, with where that alias starts.
    after_alias: Vec<(usize, Marker)>,
}

impl Repetitions {
    fn record(&mut self, event: &Event, span: Span) {
        match event {
            Event::Scalar(..) => {}
            Event::MappingStart(id, _) | Event::SequenceStart(id, _) => {
                self.open.push((*id, self.total));
            }
            Event::MappingEnd | Event::SequenceEnd => {
                if let Some((id, started)) = self.open.pop()
                    && id != 0
                {
                    self.anchored.insert(id, self.total - started);
                }
            }
            Event::Alias(id) => {
                let inside = self.anchored.get(id).copied().unwrap_or_default();
                self.total = self.total.saturating_add(inside).saturating_add(1);
                self.after_alias.push((self.total, span.start));
            }
            _ => return,
        }
        self.events += 1;
    }

    /// Refuses the document at the first alias that takes its expansions past the limit.
    fn check(&self) -> Result<(), ScanError> {
        let limit = self.events.saturating_mul(REPETITION_LIMIT);
        match self.after_alias.iter().find(|(total, _)| *total > limit) {
            Some((_, marker)) => Err(ScanError::new_str(*marker, "repetition limit exceeded")),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::YamlLocationData;
    use crate::errors::ConfigError;
    use indoc::indoc;

    fn references(source: &str) -> Vec<(String, String)> {
        let locations = YamlLocationData::parse(source).unwrap();
        let text = |span| {
            let span = locations.to_miette_span(span);
            source[span.offset()..span.offset() + span.len()]
                .trim_end()
                .to_owned()
        };
        locations
            .aliases
            .iter()
            .map(|alias| (text(alias.span), text(alias.anchor)))
            .collect()
    }

    #[test]
    fn scalar_aliases_retain_their_anchor_spans() {
        assert_eq!(
            references(indoc! {"
                first: &value sécřet
                second: *value
                third: *value
            "}),
            [
                ("*value".into(), "&value sécřet".into()),
                ("*value".into(), "&value sécřet".into())
            ]
        );
    }

    #[test]
    fn collection_aliases_retain_nested_anchor_spans() {
        assert_eq!(
            references(indoc! {"
                first: &mapping
                  values: &sequence [one, two]
                second: *mapping
                third: *sequence
            "}),
            [
                (
                    "*mapping".into(),
                    "&mapping\n  values: &sequence [one, two]".into()
                ),
                ("*sequence".into(), "&sequence [one, two".into()),
            ]
        );
    }

    #[test]
    fn aliases_only_belong_to_the_first_document() {
        assert_eq!(
            references(indoc! {"
                first: &value original
                second: *value
                ---
                first: &value later
                second: *value
            "}),
            [("*value".into(), "&value original".into())]
        );
        assert!(references("---\n---\nfirst: &value later\nsecond: *value\n").is_empty());
    }

    #[test]
    fn later_documents_still_validate_yaml_syntax() {
        assert!(load("first: &value original\nsecond: *value\n---\nbroken: [").is_err());
    }

    /// `levels` entries, each a sequence that aliases the previous entry `width` times.
    fn laughs(levels: usize, width: usize) -> String {
        let mut text = String::from("l0: &l0 [lol]\n");
        for level in 1..=levels {
            let aliases = vec![format!("*l{}", level - 1); width].join(", ");
            text.push_str(&format!("l{level}: &l{level} [{aliases}]\n"));
        }
        text
    }

    #[test]
    fn exponential_aliases_are_refused_at_the_alias_that_crosses_the_limit() {
        // Fully expanded, the last entry holds a billion copies of `lol`.
        let source = indoc! {"
        l0: &l0 [lol]
        l1: &l1 [*l0, *l0, *l0, *l0, *l0, *l0, *l0, *l0, *l0, *l0]
        l2: &l2 [*l1, *l1, *l1, *l1, *l1, *l1, *l1, *l1, *l1, *l1]
        l3: &l3 [*l2, *l2, *l2, *l2, *l2, *l2, *l2, *l2, *l2, *l2]
        l4: &l4 [*l3, *l3, *l3, *l3, *l3, *l3, *l3, *l3, *l3, *l3]
        l5: &l5 [*l4, *l4, *l4, *l4, *l4, *l4, *l4, *l4, *l4, *l4]
        l6: &l6 [*l5, *l5, *l5, *l5, *l5, *l5, *l5, *l5, *l5, *l5]
        l7: &l7 [*l6, *l6, *l6, *l6, *l6, *l6, *l6, *l6, *l6, *l6]
        l8: &l8 [*l7, *l7, *l7, *l7, *l7, *l7, *l7, *l7, *l7, *l7]
        l9: &l9 [*l8, *l8, *l8, *l8, *l8, *l8, *l8, *l8, *l8, *l8]
        "};

        let error = YamlLocationData::parse(source).unwrap_err();

        assert!(matches!(error, ConfigError::ParseError(_)));
        // The last alias on `l4` crosses the limit; nothing is expanded before the refusal.
        assert_eq!(
            error.to_string(),
            "repetition limit exceeded at byte 245 line 5 column 55"
        );
    }

    #[test]
    fn the_repetition_limit_matches_yaml_serde() {
        for levels in 1..=6 {
            for width in 1..=12 {
                let source = laughs(levels, width);
                let yaml_serde_accepts = yaml_serde::from_str::<yaml_serde::Value>(&source).is_ok();
                assert_eq!(load(&source).is_ok(), yaml_serde_accepts, "{source}");
            }
        }
    }

    #[test]
    fn the_repetition_limit_is_exact() {
        // `s` holds 10 aliases to `u`, which holds 9 aliases to `t`, so reading `s` costs 100
        // expansions. Each alias to `s` adds 101 expansions but raises the limit by only 100, so
        // it moves the total one step closer to the limit, and at the last accepted count the
        // total equals the limit exactly.
        let anchors = format!("t: &t x\nu: &u [{}]\n", ["*t"; 9].join(", "));
        let sequence = format!("{anchors}s: &s [{}]\n", ["*u"; 10].join(", "));
        let keys: Vec<_> = (0..10).map(|key| format!("k{key}: *u")).collect();
        let mapping = format!("{anchors}s: &s {{{}}}\n", keys.join(", "));

        for (anchor, last_accepted) in [(sequence, 3_091), (mapping, 4_091)] {
            let uses = |n: usize| format!("{anchor}uses: [{}]\n", vec!["*s"; n].join(", "));
            for (n, accepted) in [(last_accepted, true), (last_accepted + 1, false)] {
                let source = uses(n);
                let yaml_serde_accepts = yaml_serde::from_str::<yaml_serde::Value>(&source).is_ok();
                assert_eq!(yaml_serde_accepts, accepted, "yaml_serde with {n} aliases");
                assert_eq!(load(&source).is_ok(), accepted, "{n} aliases");
            }
        }
    }
}
