// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pair a captured button's press and release before routing guest combat.
use super::ds_fire_control::{Input, Source as FireSource};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    MouseLeft,
    MouseMiddle,
    Primary,
    TriggerRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Context {
    Blocked,
    Holstered,
    Aiming,
    Kinesis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Slash,
    Stomp,
    Throw,
    Fire(Input),
}

#[derive(Clone, Copy, Default)]
struct ButtonState {
    down: bool,
    require_neutral: bool,
    owns_fire: bool,
}

#[derive(Clone, Copy)]
struct Edge {
    button: Button,
    down: bool,
    aiming: bool,
}

#[derive(Default)]
pub(super) struct State {
    buttons: [ButtonState; 4],
    edges: VecDeque<Edge>,
}

impl Button {
    fn source(self) -> Option<FireSource> {
        match self {
            Self::MouseLeft => Some(FireSource::Mouse),
            Self::MouseMiddle => None,
            Self::Primary => Some(FireSource::Primary),
            Self::TriggerRight => Some(FireSource::Secondary),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::MouseLeft => "M1",
            Self::MouseMiddle => "MMB",
            Self::Primary => "primary button",
            Self::TriggerRight => "RT",
        }
    }
}

impl State {
    pub(super) fn edge(&mut self, button: Button, down: bool, aiming: bool) {
        let state = &mut self.buttons[button as usize];
        if state.require_neutral {
            if !down {
                *state = ButtonState::default();
            }
            return;
        }
        if std::mem::replace(&mut state.down, down) != down {
            self.edges.push_back(Edge {
                button,
                down,
                aiming,
            });
        }
    }

    pub(super) fn cancel(&mut self) {
        self.edges.clear();
        self.buttons.fill(ButtonState {
            require_neutral: true,
            ..ButtonState::default()
        });
    }

    pub(super) fn rearm_if_neutral(&mut self, button: Button, neutral: bool) {
        let state = &mut self.buttons[button as usize];
        if state.require_neutral && neutral {
            *state = ButtonState::default();
        }
    }

    pub(super) fn has_edges(&self) -> bool {
        !self.edges.is_empty()
    }

    pub(super) fn awaiting_neutral(&self) -> bool {
        self.buttons.iter().any(|state| state.require_neutral)
    }

    pub(super) fn next_action(
        &mut self,
        context: Context,
        toggle_fire: bool,
    ) -> Option<(Button, Option<Action>)> {
        let edge = self.edges.pop_front()?;
        let state = &mut self.buttons[edge.button as usize];
        let action = if edge.down {
            match (context, edge.button, edge.aiming) {
                (Context::Kinesis, Button::MouseLeft | Button::TriggerRight, _) => {
                    Some(Action::Throw)
                }
                (Context::Holstered, Button::MouseLeft | Button::Primary, false) => {
                    Some(Action::Slash)
                }
                (Context::Holstered, Button::MouseMiddle | Button::TriggerRight, false) => {
                    Some(Action::Stomp)
                }
                (Context::Aiming, Button::Primary, true) if toggle_fire => {
                    Some(Action::Fire(Input::Toggle))
                }
                (Context::Aiming, button, true) => button.source().map(|source| {
                    state.owns_fire = true;
                    let mode = match button {
                        Button::Primary => Some(false),
                        Button::TriggerRight if !toggle_fire => Some(true),
                        _ => None,
                    };
                    Action::Fire(Input::Fire(source, mode))
                }),
                _ => None,
            }
        } else if std::mem::take(&mut state.owns_fire) {
            edge.button
                .source()
                .map(|source| Action::Fire(Input::Release(source)))
        } else {
            None
        };
        Some((edge.button, action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Button::{MouseLeft, MouseMiddle, Primary, TriggerRight};
    use Context::{Aiming, Blocked, Holstered, Kinesis};

    fn tap(button: Button, context: Context, aiming: bool, toggle: bool) -> [Option<Action>; 2] {
        let mut input = State::default();
        input.edge(button, true, aiming);
        input.edge(button, false, false);
        [
            input.next_action(context, toggle).unwrap().1,
            input.next_action(context, toggle).unwrap().1,
        ]
    }

    #[test]
    fn holstered_buttons_have_independent_actions_and_no_fire_release() {
        assert_eq!(
            tap(Primary, Holstered, false, true),
            [Some(Action::Slash), None]
        );
        assert_eq!(
            tap(MouseLeft, Holstered, false, true),
            [Some(Action::Slash), None]
        );
        assert_eq!(
            tap(MouseMiddle, Holstered, false, true),
            [Some(Action::Stomp), None]
        );
        assert_eq!(
            tap(TriggerRight, Holstered, false, true),
            [Some(Action::Stomp), None]
        );
    }

    #[test]
    fn aims_keep_the_original_fire_modes_and_select_once() {
        assert_eq!(
            tap(Primary, Aiming, true, true),
            [Some(Action::Fire(Input::Toggle)), None]
        );
        for (button, toggle, mode) in [
            (TriggerRight, true, None),
            (TriggerRight, false, Some(true)),
            (Primary, false, Some(false)),
            (MouseLeft, true, None),
        ] {
            let source = button.source().unwrap();
            assert_eq!(
                tap(button, Aiming, true, toggle),
                [
                    Some(Action::Fire(Input::Fire(source, mode))),
                    Some(Action::Fire(Input::Release(source))),
                ]
            );
        }
        assert_eq!(tap(MouseMiddle, Aiming, true, false), [None, None]);
    }

    #[test]
    fn kinesis_preempts_melee_and_fire_only_for_the_two_throw_buttons() {
        assert_eq!(
            tap(MouseLeft, Kinesis, false, true),
            [Some(Action::Throw), None]
        );
        assert_eq!(
            tap(TriggerRight, Kinesis, true, false),
            [Some(Action::Throw), None]
        );
        assert_eq!(tap(Primary, Kinesis, false, true), [None, None]);
    }

    #[test]
    fn changing_aim_or_menu_does_not_reinterpret_the_same_press() {
        assert_eq!(tap(Primary, Aiming, false, true), [None, None]);
        assert_eq!(tap(TriggerRight, Holstered, true, true), [None, None]);
        assert_eq!(tap(Primary, Blocked, false, true), [None, None]);
        let mut input = State::default();
        input.edge(MouseLeft, true, true);
        assert_eq!(
            input.next_action(Aiming, false),
            Some((
                MouseLeft,
                Some(Action::Fire(Input::Fire(FireSource::Mouse, None)))
            ))
        );
        input.edge(MouseLeft, false, false);
        assert_eq!(
            input.next_action(Blocked, false),
            Some((
                MouseLeft,
                Some(Action::Fire(Input::Release(FireSource::Mouse)))
            ))
        );
    }

    #[test]
    fn cancellation_drops_old_work_and_requires_neutral_before_next_press() {
        let mut input = State::default();
        input.edge(TriggerRight, true, true);
        input.cancel();
        input.edge(TriggerRight, true, false);
        input.rearm_if_neutral(TriggerRight, false);
        assert!(!input.has_edges());
        input.rearm_if_neutral(TriggerRight, true);
        input.edge(TriggerRight, true, false);
        input.edge(TriggerRight, true, false);
        assert_eq!(
            input.next_action(Holstered, true),
            Some((TriggerRight, Some(Action::Stomp)))
        );
        assert!(!input.has_edges());
    }
}
