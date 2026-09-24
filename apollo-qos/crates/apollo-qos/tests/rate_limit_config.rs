use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_qos::rate_limit::config::LimitConfig;
use apollo_qos::rate_limit::config::LimitEntryConfig;
use apollo_qos::rate_limit::config::Mode;
use apollo_qos::rate_limit::config::OnUnavailableConfig;
use apollo_qos::rate_limit::config::RateConfig;
use apollo_qos::rate_limit::config::RateError;
use apollo_qos::rate_limit::config::StateLimits;
use indoc::indoc;
use serde::Serialize;
use std::collections::HashMap;
use std::time::Duration;

mod common;
use common::parse_config_with_vars;
use common::print_miette;

/// A product configuration embedding a named map of limits.
#[configuration]
#[derive(PartialEq, Serialize)]
struct Limits {
    limits: HashMap<String, LimitEntryConfig>,
}

fn parse_error<T: apollo_configuration::Configuration + std::fmt::Debug>(yaml: &str) -> String {
    let error = parse_yaml::<T>(yaml, &Default::default()).expect_err("should be invalid");
    print_miette(&error)
}

#[test]
fn parses_every_scope_and_unavailable_policy() {
    let limits: Limits = parse_yaml(
        indoc! {r#"
            limits:
              burst_guard:
                local:
                  max: 200
                  per: 2s
                  max_keys: 100000
              require_store:
                global:
                  max: 1000
                  per: 1s
                  on_unavailable: deny
              permit_during_outage:
                mode: observe
                global:
                  max: 1000
                  per: 1s
                  key_prefix: v2
                  on_unavailable: allow
              bound_during_outage:
                global:
                  max: 1000
                  per: 1s
                  on_unavailable:
                    local:
                      max: 3000
                      per: 60s
                      max_keys: 100000
        "#},
        &Default::default(),
    )
    .expect("valid configuration");

    assert_eq!(limits.limits["burst_guard"].mode, Mode::Enforce);
    assert_eq!(limits.limits["permit_during_outage"].mode, Mode::Observe);

    let LimitConfig::Local(local) = &limits.limits["burst_guard"].limit else {
        panic!("burst_guard should be local");
    };
    assert_eq!(local.rate.max(), 200);
    assert_eq!(local.rate.per(), Duration::from_secs(2));
    assert_eq!(local.max_keys, 100_000);

    let LimitConfig::Global(global) = &limits.limits["permit_during_outage"].limit else {
        panic!("permit_during_outage should be global");
    };
    assert_eq!(global.key_prefix.as_deref(), Some("v2"));
    assert_eq!(global.on_unavailable, OnUnavailableConfig::Allow);

    let LimitConfig::Global(global) = &limits.limits["bound_during_outage"].limit else {
        panic!("bound_during_outage should be global");
    };
    let OnUnavailableConfig::Local(fallback) = &global.on_unavailable else {
        panic!("bound_during_outage should fall back locally");
    };
    assert_eq!(
        fallback.rate,
        RateConfig::new(3000, Duration::from_secs(60)).unwrap()
    );
    assert_eq!(fallback.max_keys, 100_000);
}

#[test]
fn equivalent_durations_produce_equal_rates() {
    let seconds: RateConfig = parse_yaml("{ max: 3, per: 1s }", &Default::default()).unwrap();
    let millis: RateConfig = parse_yaml("{ max: 3, per: 1000ms }", &Default::default()).unwrap();
    assert_eq!(seconds, millis);
}

#[test]
fn serialized_configuration_parses_back_to_the_same_value() {
    let yaml = indoc! {r#"
        limits:
          observed:
            mode: observe
            global:
              max: 10
              per: 1m 30s
              key_prefix: v2
              on_unavailable:
                local:
                  max: 5
                  per: 250ms
                  max_keys: 10
          enforced:
            local:
              max: 1
              per: 1us
              max_keys: 1
    "#};
    let limits: Limits = parse_yaml(yaml, &Default::default()).unwrap();

    // serde_yaml writes enum variants as YAML tags, so serialize to the JSON data model: the
    // shape the configuration schema describes.
    let serialized = serde_json::to_string(&limits).unwrap();
    let reparsed: Limits = parse_yaml(&serialized, &Default::default()).unwrap();
    assert_eq!(limits, reparsed);
}

#[test]
fn rejects_an_entry_with_both_scopes() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          both:
            local: { max: 1, per: 1s, max_keys: 1 }
            global: { max: 1, per: 1s, on_unavailable: deny }
    "#}), @"
    apollo::configuration::parse

      × failed to parse value: a limit must set exactly one of `local` or `global`
       ╭─[3:5]
     2 │       both:
     3 │ ╭─▶     local: { max: 1, per: 1s, max_keys: 1 }
     4 │ ├─▶     global: { max: 1, per: 1s, on_unavailable: deny }
       · ╰──── this value could not be parsed
       ╰────
    ");
}

#[test]
fn rejects_an_entry_without_a_scope() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          neither:
            mode: enforce
    "#}), @"
    apollo::configuration::parse

      × failed to parse value: a limit must set exactly one of `local` or `global`
       ╭─[3:5]
     2 │   neither:
     3 │     mode: enforce
       ·     ───────┬──────
       ·            ╰── this value could not be parsed
       ╰────
    ");
}

#[test]
fn requires_an_explicit_unavailable_policy() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          shared:
            global: { max: 1, per: 1s }
    "#}), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × "on_unavailable" is a required property
       ╭─[3:13]
     2 │   shared:
     3 │     global: { max: 1, per: 1s }
       ·             ─────────┬────────
       ·                      ╰── "on_unavailable" is a required property
       ╰────
    "#);
}

#[test]
fn rejects_combined_unavailable_policies() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          shared:
            global:
              max: 1
              per: 1s
              on_unavailable:
                allow: {}
                local: { max: 1, per: 1s, max_keys: 1 }
    "#}), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × {"allow":{},"local":{"max":1,"max_keys":1,"per":"1s"}} is not valid under any of the schemas listed in the 'oneOf' keyword
       ╭─[7:9]
     6 │           on_unavailable:
     7 │ ╭─▶         allow: {}
     8 │ ├─▶         local: { max: 1, per: 1s, max_keys: 1 }
       · ╰──── {"allow":{},"local":{"max":1,"max_keys":1,"per":"1s"}} is not valid under any of the schemas listed in the 'oneOf' keyword
       ╰────
    "#);
}

#[test]
fn requires_max_keys_for_local_maps() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          burst:
            local: { max: 1, per: 1s }
    "#}), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × "max_keys" is a required property
       ╭─[3:12]
     2 │   burst:
     3 │     local: { max: 1, per: 1s }
       ·            ─────────┬────────
       ·                     ╰── "max_keys" is a required property
       ╰────
    "#);
}

#[test]
fn rejects_connection_settings_in_a_limit_entry() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          shared:
            global:
              max: 1
              per: 1s
              on_unavailable: deny
              namespace: tenant-a
    "#}), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × Additional properties are not allowed ('namespace' was unexpected)
       ╭─[7:7]
     6 │       on_unavailable: deny
     7 │       namespace: tenant-a
       ·       ────┬────
       ·           ╰── Additional properties are not allowed ('namespace' was unexpected)
       ╰────
    ");
}

#[test]
fn rejects_max_outside_its_bounds() {
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 0, per: 1s }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 0 is less than the minimum of 1
       ╭────
     1 │ { max: 0, per: 1s }
       ·        ┬
       ·        ╰── 0 is less than the minimum of 1
       ╰────
    ");
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 1000001, per: 1s }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 1000001 is greater than the maximum of 1000000
       ╭────
     1 │ { max: 1000001, per: 1s }
       ·        ───┬───
       ·           ╰── 1000001 is greater than the maximum of 1000000
       ╰────
    ");
}

#[test]
fn rejects_per_outside_its_bounds() {
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 1, per: 0s }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × `per` must be a whole number of microseconds from 1µs through 24h
       ╭────
     1 │ { max: 1, per: 0s }
       ·                ─┬
       ·                 ╰── `per` must be a whole number of microseconds from 1µs through 24h
       ╰────
    ");
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 1, per: 1500ns }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × `per` must be a whole number of microseconds from 1µs through 24h
       ╭────
     1 │ { max: 1, per: 1500ns }
       ·                ───┬──
       ·                   ╰── `per` must be a whole number of microseconds from 1µs through 24h
       ╰────
    ");
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 1, per: 24h 1us }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × `per` must be a whole number of microseconds from 1µs through 24h
       ╭────
     1 │ { max: 1, per: 24h 1us }
       ·                ───┬───
       ·                   ╰── `per` must be a whole number of microseconds from 1µs through 24h
       ╰────
    ");
}

#[test]
fn rejects_an_allowance_beyond_exact_arithmetic() {
    // 1000000 × 24h is 8.64e16 µs, beyond 2^52-1.
    insta::assert_snapshot!(parse_error::<RateConfig>("{ max: 1000000, per: 24h }"), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × `max` multiplied by `per` in microseconds must not exceed 4503599627370495
       ╭────
     1 │ { max: 1000000, per: 24h }
       ·                      ─┬─
       ·                       ╰── `max` multiplied by `per` in microseconds must not exceed 4503599627370495
       ╰────
    ");
    // The largest `per` for max 1000000 still fits.
    parse_yaml::<RateConfig>("{ max: 1000000, per: 4503599627us }", &Default::default())
        .expect("allowance at the bound is valid");
}

#[test]
fn reports_invalid_fallback_rates_at_their_path() {
    insta::assert_snapshot!(parse_error::<Limits>(indoc! {r#"
        limits:
          shared:
            global:
              max: 1
              per: 1s
              on_unavailable:
                local: { max: 1, per: 1500ns, max_keys: 1 }
    "#}), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × `per` must be a whole number of microseconds from 1µs through 24h
       ╭─[7:31]
     6 │       on_unavailable:
     7 │         local: { max: 1, per: 1500ns, max_keys: 1 }
       ·                               ───┬──
       ·                                  ╰── `per` must be a whole number of microseconds from 1µs through 24h
       ╰────
    ");
}

#[test]
fn rejects_a_key_prefix_longer_than_256_bytes() {
    // 129 two-byte characters: 258 bytes.
    let prefix = "é".repeat(129);
    let error = parse_config_with_vars::<LimitEntryConfig>(
        indoc! {r#"
            global:
              max: 1
              per: 1s
              key_prefix: ${env.PREFIX}
              on_unavailable: deny
        "#},
        &[("PREFIX", &prefix)],
    )
    .expect_err("prefix is too long");
    assert!(print_miette(&error).contains("must be at most 256 bytes"));
}

#[test]
fn state_limits_have_no_defaults_and_bounded_values() {
    insta::assert_snapshot!(parse_error::<StateLimits>("{ max_generations: 1024 }"), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × "max_total_keys" is a required property
       ╭────
     1 │ { max_generations: 1024 }
       · ────────────┬───────────
       ·             ╰── "max_total_keys" is a required property
       ╰────
    "#);
    insta::assert_snapshot!(
        parse_error::<StateLimits>("{ max_generations: 65537, max_total_keys: 10000001 }"),
        @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 65537 is greater than the maximum of 65536
       ╭────
     1 │ { max_generations: 65537, max_total_keys: 10000001 }
       ·                    ──┬──
       ·                      ╰── 65537 is greater than the maximum of 65536
       ╰────

    Error: apollo::configuration::validation

      × 10000001 is greater than the maximum of 10000000
       ╭────
     1 │ { max_generations: 65537, max_total_keys: 10000001 }
       ·                                           ────┬───
       ·                                               ╰── 10000001 is greater than the maximum of 10000000
       ╰────
    "
    );
    let limits: StateLimits = parse_yaml(
        "{ max_generations: 65536, max_total_keys: 10000000 }",
        &Default::default(),
    )
    .unwrap();
    assert_eq!(limits.max_generations, 65_536);
}

#[test]
fn programmatic_rates_share_the_configuration_bounds() {
    assert_eq!(
        RateConfig::new(0, Duration::from_secs(1)),
        Err(RateError::Max)
    );
    assert_eq!(
        RateConfig::new(1, Duration::from_nanos(1_500)),
        Err(RateError::Per)
    );
    assert_eq!(
        RateConfig::new(1_000_000, Duration::from_secs(86_400)),
        Err(RateError::Allowance)
    );
    assert!(RateConfig::new(1_000_000, Duration::from_micros(4_503_599_627)).is_ok());
}

#[test]
fn json_schema() {
    insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<LimitEntryConfig>());
    insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<StateLimits>());
}

#[test]
fn checks_refuse_rates_deserialized_without_validation() {
    use apollo_qos::rate_limit::store::ClientKey;
    use apollo_qos::rate_limit::store::IdentityError;
    use apollo_qos::rate_limit::store::LimitCheck;
    use apollo_qos::rate_limit::store::ScopedLimitName;

    // Plain serde skips apollo-configuration's validation, as a policy service's JSON might.
    let cases = [
        (serde_json::json!({ "max": 0, "per": "1s" }), RateError::Max),
        (
            serde_json::json!({ "max": 1, "per": "1ns" }),
            RateError::Per,
        ),
        (
            serde_json::json!({ "max": 1, "per": "1500ns" }),
            RateError::Per,
        ),
        (
            serde_json::json!({ "max": 1000000, "per": "24h" }),
            RateError::Allowance,
        ),
    ];
    for (json, expected) in cases {
        let rate: RateConfig = serde_json::from_value(json).expect("serde skips validation");
        let check = LimitCheck::new(
            Mode::Enforce,
            ScopedLimitName::new("limit").unwrap(),
            None,
            rate,
            &ClientKey::new("client").unwrap(),
        );
        assert_eq!(check.err(), Some(IdentityError::Rate(expected)));
    }
}
