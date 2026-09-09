use std::collections::HashMap;

use saphyr::{MarkedYamlOwned, YamlLoader};
use saphyr_parser::{Event, Marker, Parser, ScanError, Span, SpannedEventReceiver};

#[derive(Debug, PartialEq)]
pub(super) struct Alias {
    pub(super) span: Span,
    pub(super) anchor: Span,
}

pub(super) fn load(source: &str) -> Result<(Vec<MarkedYamlOwned>, Vec<Alias>), ScanError> {
    let mut receiver = AliasReceiver::default();
    Parser::new_from_str(source).load(&mut receiver, true)?;
    Ok((receiver.loader.into_documents(), receiver.aliases))
}

#[derive(Default)]
struct AliasReceiver<'input> {
    loader: YamlLoader<'input, MarkedYamlOwned>,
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
        self.loader.on_event(event, span);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::YamlLocationData;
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
                ("*value".into(), "sécřet".into()),
                ("*value".into(), "sécřet".into())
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
                ("*mapping".into(), "values: &sequence [one, two]".into()),
                ("*sequence".into(), "[one, two".into()),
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
            [("*value".into(), "original".into())]
        );
        assert!(references("---\n---\nfirst: &value later\nsecond: *value\n").is_empty());
    }

    #[test]
    fn later_documents_still_validate_yaml_syntax() {
        assert!(load("first: &value original\nsecond: *value\n---\nbroken: [").is_err());
    }
}
