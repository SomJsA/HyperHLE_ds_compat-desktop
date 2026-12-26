//! Pure opt-in policy. Unsupported data and mismatches retain original execution.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Off,
    Shadow,
    Host,
}
impl Mode {
    pub(crate) fn parse(value: Option<&str>) -> Self {
        match value {
            Some("shadow") => Self::Shadow,
            Some("host") => Self::Host,
            _ => Self::Off,
        }
    }
}
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum Action {
    Native,
    Compare,
    Host,
}
pub(crate) fn choose(
    mode: Mode,
    disabled: bool,
    matched: u64,
    host_since_check: u16,
    calls: u64,
    eligible: bool,
    force_every: u64,
) -> Action {
    if mode == Mode::Off
        || !eligible
        || (mode == Mode::Host && disabled)
        || (force_every != 0 && calls % force_every == 0)
    {
        return Action::Native;
    }
    if mode == Mode::Shadow || matched < 64 || host_since_check >= 255 {
        Action::Compare
    } else {
        Action::Host
    }
}
pub(crate) fn supports_layout(normal: bool, first: u32, strides: [usize; 3]) -> bool {
    !normal || first == 0 || strides == [12, 4, 16]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_host_output_before_actual_calibration_or_after_any_mismatch() {
        for matched in 0..64 {
            assert_eq!(
                choose(Mode::Host, false, matched, 0, 100, true, 0),
                Action::Compare
            );
        }
        assert_eq!(choose(Mode::Host, false, 64, 0, 100, true, 0), Action::Host);
        assert_eq!(
            choose(Mode::Host, true, 1000, 0, 100, true, 0),
            Action::Native
        );
        assert_eq!(
            choose(Mode::Host, false, 1000, 0, 100, false, 0),
            Action::Native
        );
    }
    #[test]
    fn periodic_and_forced_native_paths_cannot_be_skipped() {
        assert_eq!(
            choose(Mode::Host, false, 1000, 255, 256, true, 0),
            Action::Compare
        );
        assert_eq!(
            choose(Mode::Host, false, 1000, 0, 34, true, 17),
            Action::Native
        );
        assert_eq!(
            choose(Mode::Host, false, 1000, 0, 35, true, 17),
            Action::Host
        );
        assert_eq!(
            choose(Mode::Shadow, false, 1000, 0, 35, true, 0),
            Action::Compare
        );
        for text in [None, Some(""), Some("1"), Some("unknown")] {
            assert_eq!(Mode::parse(text), Mode::Off);
        }
    }

    #[test]
    fn ineligible_or_forced_native_call_does_not_pay_a_pending_recheck() {
        assert_eq!(
            choose(Mode::Host, false, 64, 254, 509, true, 0),
            Action::Host
        );
        assert_eq!(
            choose(Mode::Host, false, 64, 255, 510, true, 17),
            Action::Native
        );
        assert_eq!(
            choose(Mode::Host, false, 64, 255, 511, false, 0),
            Action::Native
        );
        assert_eq!(
            choose(Mode::Host, false, 64, 255, 513, true, 0),
            Action::Compare
        );
        assert_eq!(choose(Mode::Host, false, 65, 0, 514, true, 0), Action::Host);
    }

    #[test]
    fn nonzero_normal_offset_requires_packed_arrays() {
        assert!(supports_layout(true, 1, [12, 4, 16]));
        for padded in [[16, 4, 16], [12, 8, 16], [12, 4, 32]] {
            assert!(!supports_layout(true, 1, padded));
            assert!(supports_layout(false, 1, padded));
            assert!(supports_layout(true, 0, padded));
        }
    }
}
