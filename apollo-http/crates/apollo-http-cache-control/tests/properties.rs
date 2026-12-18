//! Combining is order- and grouping-independent, unchanged by repeating an input, and never more
//! permissive than any input, for generated headers: directive names in random case, split across
//! lines, repeated, with and without `max-age`, with an `Age`, received at different times, and
//! responses with no `Cache-Control` header at all.

use std::time::Duration;
use std::time::Instant;

use apollo_http_cache_control::CacheControl;
use apollo_http_cache_control::Combined;
use http::HeaderMap;
use http::header::AGE;
use http::header::CACHE_CONTROL;
use proptest::prelude::*;

/// One upstream response: its `Cache-Control` lines (`None` when it sends no header), its `Age`
/// and how many seconds after the start of the test it was received.
#[derive(Clone, Debug)]
struct Response {
    cache_control: Option<Vec<String>>,
    age: Option<u64>,
    received_after: u64,
}

impl Response {
    fn parse(&self, start: Instant) -> Option<CacheControl> {
        let lines = self.cache_control.as_ref()?;
        let mut headers = HeaderMap::new();
        for line in lines {
            headers.append(CACHE_CONTROL, line.parse().unwrap());
        }
        if let Some(age) = self.age {
            headers.insert(AGE, age.into());
        }
        let received_at = start + Duration::from_secs(self.received_after);
        CacheControl::from_headers(&headers, received_at)
    }
}

fn random_case(name: &str, mask: u32) -> String {
    name.chars()
        .enumerate()
        .map(|(index, c)| {
            if mask & (1 << (index % 32)) != 0 {
                c.to_ascii_uppercase()
            } else {
                c
            }
        })
        .collect()
}

fn directive() -> impl Strategy<Value = String> {
    // An argument with no number of seconds, as in `max-age` or `max-age=soon`, now and then.
    let seconds = || {
        prop_oneof![
            12 => (0u64..600).prop_map(|s| format!("={s}")),
            1 => Just(String::new()),
            1 => Just("=".to_owned()),
            1 => Just("=soon".to_owned()),
        ]
    };
    let name = prop_oneof![
        1 => Just("no-store".to_owned()),
        3 => Just("no-cache".to_owned()),
        1 => Just(r#"no-cache="Set-Cookie, X-Token""#.to_owned()),
        3 => Just("private".to_owned()),
        6 => Just("public".to_owned()),
        2 => Just("must-revalidate".to_owned()),
        2 => Just("proxy-revalidate".to_owned()),
        1 => Just("no-transform".to_owned()),
        1 => Just("must-understand".to_owned()),
        2 => Just("immutable".to_owned()),
        1 => Just("x-extension=1".to_owned()),
        6 => seconds().prop_map(|s| format!("max-age{s}")),
        3 => seconds().prop_map(|s| format!("s-maxage{s}")),
        2 => seconds().prop_map(|s| format!("stale-while-revalidate{s}")),
        2 => seconds().prop_map(|s| format!("stale-if-error{s}")),
    ];
    (name, any::<u32>()).prop_map(|(name, mask)| random_case(&name, mask))
}

fn response() -> impl Strategy<Value = Response> {
    let line = prop::collection::vec(directive(), 0..4).prop_map(|members| members.join(", "));
    let cache_control = prop::option::weighted(0.85, prop::collection::vec(line, 1..3));
    (cache_control, prop::option::of(0u64..300), 0u64..120).prop_map(
        |(cache_control, age, received_after)| Response {
            cache_control,
            age,
            received_after,
        },
    )
}

fn responses() -> impl Strategy<Value = Vec<Response>> {
    prop::collection::vec(response(), 1..6)
}

fn combine(start: Instant, responses: &[Response]) -> Combined {
    responses
        .iter()
        .map(|response| response.parse(start))
        .collect()
}

/// `result` allows nothing `input` does not, reading every lifetime at `now`.
fn no_more_permissive(
    result: &CacheControl,
    input: &CacheControl,
    now: Instant,
) -> Result<(), TestCaseError> {
    if input.no_store() || result.no_store() {
        prop_assert!(result.no_store());
        return Ok(());
    }
    prop_assert!(result.private() || !input.private());
    prop_assert!(result.no_cache() || !input.no_cache());
    prop_assert!(result.must_revalidate() || !input.must_revalidate());
    prop_assert!(result.proxy_revalidate() || !input.proxy_revalidate());
    prop_assert!(!result.public() || input.public());
    prop_assert!(!result.immutable() || input.immutable());
    for (result, input) in [
        (result.max_age(now), input.max_age(now)),
        (result.shared_max_age(now), input.shared_max_age(now)),
    ] {
        match input {
            Some(input) => prop_assert!(result.is_some_and(|result| result <= input)),
            None => prop_assert!(result.is_none_or(|result| result.is_zero())),
        }
    }
    for (result, input) in [
        (
            result.stale_while_revalidate(),
            input.stale_while_revalidate(),
        ),
        (result.stale_if_error(), input.stale_if_error()),
    ] {
        prop_assert!(result.is_none_or(|result| input.is_some_and(|input| result <= input)));
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn order_does_not_matter(
        (responses, shuffled) in responses()
            .prop_flat_map(|responses| (Just(responses.clone()), Just(responses).prop_shuffle())),
    ) {
        let start = Instant::now();
        prop_assert_eq!(combine(start, &responses), combine(start, &shuffled));
    }

    #[test]
    fn grouping_does_not_matter(a in responses(), b in responses(), c in responses()) {
        let start = Instant::now();
        let (a, b, c) = (combine(start, &a), combine(start, &b), combine(start, &c));

        let mut left = a.clone();
        left.merge(&b);
        left.merge(&c);

        let mut right = b.clone();
        right.merge(&c);
        let mut right_outer = a;
        right_outer.merge(&right);

        prop_assert_eq!(left, right_outer);
    }

    #[test]
    fn merging_matches_adding_every_input(a in responses(), b in responses()) {
        let start = Instant::now();
        let mut merged = combine(start, &a);
        merged.merge(&combine(start, &b));
        let all: Vec<_> = a.into_iter().chain(b).collect();
        prop_assert_eq!(merged, combine(start, &all));
    }

    #[test]
    fn combining_with_itself_changes_nothing(responses in responses()) {
        let start = Instant::now();
        let combined = combine(start, &responses);
        let mut twice = combined.clone();
        twice.merge(&combined);
        prop_assert_eq!(&twice, &combined);

        for response in &responses {
            if let Some(value) = response.parse(start) {
                let alone: Combined = [Some(&value), Some(&value)].into_iter().collect();
                let finished = alone.finish();
                prop_assert!(finished.no_store() || finished == value);
            }
        }
    }

    #[test]
    fn never_more_permissive_than_any_input(responses in responses(), read_after in 0u64..300) {
        let start = Instant::now();
        let now = start + Duration::from_secs(read_after);
        let result = combine(start, &responses).finish();
        for response in &responses {
            // A response with no Cache-Control header allows nothing.
            let input = response.parse(start).unwrap_or(CacheControl::NO_STORE);
            no_more_permissive(&result, &input, now)?;
        }
    }
}
