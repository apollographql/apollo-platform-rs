//! Lets each call choose whether the circuit enforces or only measures it.

use super::Mode;

/// Chooses the [`Mode`] of one call through a circuit, from its request.
///
/// Returns `Some(Mode::Measure)` to forward a call the circuit would refuse,
/// `Some(Mode::Enforce)` to refuse it, or `None` to follow the circuit's configured `mode`.
/// Either way the circuit decides the call exactly as it would otherwise: the ramp's share is
/// spent and trial slots are taken whatever the call's mode, and the outcome of a forwarded
/// call is not recorded. Only what the caller gets back changes.
///
/// Any `Fn(&Req) -> Option<Mode>` implements it. Give one to a layer with
/// [`CircuitBreakerLayer::with_call_mode`](super::CircuitBreakerLayer::with_call_mode).
pub trait ChooseCallMode<Req> {
    /// Returns the mode for the call that sends `request`, or `None` for the circuit's mode.
    fn call_mode(&self, request: &Req) -> Option<Mode>;
}

impl<F, Req> ChooseCallMode<Req> for F
where
    F: Fn(&Req) -> Option<Mode>,
{
    fn call_mode(&self, request: &Req) -> Option<Mode> {
        self(request)
    }
}

/// Every call follows the circuit's configured `mode`.
///
/// The default for a [`CircuitBreakerLayer`](super::CircuitBreakerLayer) built without
/// [`with_call_mode`](super::CircuitBreakerLayer::with_call_mode).
#[derive(Clone, Copy, Debug, Default)]
pub struct CircuitMode {
    _private: (),
}

impl<Req> ChooseCallMode<Req> for CircuitMode {
    fn call_mode(&self, _request: &Req) -> Option<Mode> {
        None
    }
}
