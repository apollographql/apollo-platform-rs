//! The bounded class labels that rate-limit metrics carry in place of limit names.

use opentelemetry::StringValue;
use std::collections::HashSet;
use std::sync::Arc;

/// The most policy classes one [`AllowedClasses`] may list.
const MAX_POLICY_CLASSES: usize = 16;

/// The most rate classes one [`AllowedClasses`] may list.
const MAX_RATE_CLASSES: usize = 8;

/// The class every value outside the allowed lists records as.
const OTHER: &str = "other";

/// The two class labels a [`ResolvedLimit`](super::ResolvedLimit) gives its metrics.
///
/// Rate-limit metrics never carry limit names, which may be unbounded. They carry a
/// `policy_class`, such as `edge` or `account`, and a `rate_class`, such as `default` or
/// `priority`, instead. A class outside the layer's [`AllowedClasses`] records as `other`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MetricClasses {
    policy_class: Arc<str>,
    rate_class: Arc<str>,
}

impl MetricClasses {
    /// Label metrics with `policy_class` and `rate_class`.
    pub fn new(policy_class: impl Into<Arc<str>>, rate_class: impl Into<Arc<str>>) -> Self {
        Self {
            policy_class: policy_class.into(),
            rate_class: rate_class.into(),
        }
    }
}

/// The policy and rate classes a layer's metrics may carry.
///
/// # Example
/// ```rust
/// use apollo_qos::rate_limit::layer::AllowedClasses;
///
/// let classes = AllowedClasses::new(["edge", "account"], ["default", "priority"])?;
/// # Ok::<(), apollo_qos::rate_limit::layer::ClassesError>(())
/// ```
#[derive(Debug, Clone)]
pub struct AllowedClasses {
    policy_classes: Arc<HashSet<Arc<str>>>,
    rate_classes: Arc<HashSet<Arc<str>>>,
}

/// Invalid [`AllowedClasses`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ClassesError {
    /// More than 16 distinct policy classes.
    #[error("at most {MAX_POLICY_CLASSES} policy classes may be listed")]
    TooManyPolicyClasses,
    /// More than 8 distinct rate classes.
    #[error("at most {MAX_RATE_CLASSES} rate classes may be listed")]
    TooManyRateClasses,
    /// A list names `other`, which records every class outside the lists.
    #[error("`other` is reserved for classes outside the lists")]
    ReservedClass,
}

impl AllowedClasses {
    /// Allow at most 16 `policy_classes` and 8 `rate_classes`. Repeated values count once.
    ///
    /// # Errors
    /// Returns [`ClassesError`] when a list is too long or names `other`.
    pub fn new<P, R>(
        policy_classes: impl IntoIterator<Item = P>,
        rate_classes: impl IntoIterator<Item = R>,
    ) -> Result<Self, ClassesError>
    where
        P: Into<Arc<str>>,
        R: Into<Arc<str>>,
    {
        let policy_classes =
            list(policy_classes, MAX_POLICY_CLASSES).ok_or(ClassesError::TooManyPolicyClasses)?;
        let rate_classes =
            list(rate_classes, MAX_RATE_CLASSES).ok_or(ClassesError::TooManyRateClasses)?;
        if policy_classes.contains(OTHER) || rate_classes.contains(OTHER) {
            return Err(ClassesError::ReservedClass);
        }
        Ok(Self {
            policy_classes: Arc::new(policy_classes),
            rate_classes: Arc::new(rate_classes),
        })
    }

    /// The labels `classes` records as.
    pub(crate) fn labels(&self, classes: &MetricClasses) -> ClassLabels {
        ClassLabels {
            policy_class: label(&self.policy_classes, &classes.policy_class),
            rate_class: label(&self.rate_classes, &classes.rate_class),
        }
    }
}

/// The distinct values, or `None` when there are more than `max`.
fn list<T: Into<Arc<str>>>(
    values: impl IntoIterator<Item = T>,
    max: usize,
) -> Option<HashSet<Arc<str>>> {
    let values: HashSet<Arc<str>> = values.into_iter().map(Into::into).collect();
    (values.len() <= max).then_some(values)
}

fn label(allowed: &HashSet<Arc<str>>, class: &str) -> StringValue {
    allowed
        .get(class)
        .map_or(StringValue::from(OTHER), |class| class.clone().into())
}

/// The class labels a limit records with, each either an allowed class or `other`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ClassLabels {
    pub(crate) policy_class: StringValue,
    pub(crate) rate_class: StringValue,
}

impl ClassLabels {
    /// The labels of a check with no classes, which record as `other`.
    pub(crate) fn other() -> Self {
        Self {
            policy_class: OTHER.into(),
            rate_class: OTHER.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(allowed: &AllowedClasses, policy: &str, rate: &str) -> (String, String) {
        let labels = allowed.labels(&MetricClasses::new(policy, rate));
        (
            labels.policy_class.as_str().to_string(),
            labels.rate_class.as_str().to_string(),
        )
    }

    #[test]
    fn listed_classes_record_as_themselves_and_others_as_other() {
        let allowed = AllowedClasses::new(["edge"], ["default"]).unwrap();
        assert_eq!(
            labels(&allowed, "edge", "default"),
            ("edge".into(), "default".into())
        );
        assert_eq!(
            labels(&allowed, "user-42", "gold"),
            ("other".into(), "other".into())
        );
    }

    #[test]
    fn each_list_has_its_own_bound_and_repeats_count_once() {
        let policies: Vec<String> = (0..MAX_POLICY_CLASSES).map(|i| format!("p{i}")).collect();
        let rates: Vec<String> = (0..MAX_RATE_CLASSES).map(|i| format!("r{i}")).collect();
        assert!(AllowedClasses::new(policies.clone(), rates.clone()).is_ok());
        assert!(AllowedClasses::new(["a", "a"].repeat(MAX_POLICY_CLASSES), ["b"]).is_ok());

        let mut too_many = policies.clone();
        too_many.push("extra".into());
        assert_eq!(
            AllowedClasses::new(too_many, rates.clone()).err(),
            Some(ClassesError::TooManyPolicyClasses)
        );
        let mut too_many = rates;
        too_many.push("extra".into());
        assert_eq!(
            AllowedClasses::new(policies, too_many).err(),
            Some(ClassesError::TooManyRateClasses)
        );
    }

    #[test]
    fn other_cannot_be_listed() {
        for (policy, rate) in [("other", "default"), ("edge", "other")] {
            assert_eq!(
                AllowedClasses::new([policy], [rate]).err(),
                Some(ClassesError::ReservedClass)
            );
        }
    }
}
