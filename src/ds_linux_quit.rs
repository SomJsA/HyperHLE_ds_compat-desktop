/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

//! Linux quit confirmation when SDL's native message box is unavailable.

use crate::font::{Font, TextAlignment};
use crate::paths;
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::pixels::Color;
use sdl2::rect::{Point, Rect};
use sdl2::render::Canvas;
use sdl2::video::Window;
use sdl2::EventPump;
use std::io::Read;

const WIDTH: u32 = 424;
const HEIGHT: u32 = 148;
const TITLE: &str = "Quit Dead Space Mobile?";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Choice {
    Cancel,
    Quit,
}

const CHOICES: [Choice; 2] = [Choice::Cancel, Choice::Quit];

fn button(choice: Choice) -> Rect {
    let x = match choice {
        Choice::Cancel => 24,
        Choice::Quit => 244,
    };
    Rect::new(x, 90, 156, 38)
}

fn button_at(x: i32, y: i32) -> Option<Choice> {
    CHOICES
        .into_iter()
        .find(|choice| button(*choice).contains_point(Point::new(x, y)))
}

fn decision(event: &Event, dialog: u32, pressed: &mut Option<Choice>) -> Option<Choice> {
    match *event {
        Event::Window {
            window_id,
            win_event: WindowEvent::Close,
            ..
        } if window_id == dialog => {
            return Some(Choice::Cancel);
        }
        Event::Window {
            window_id,
            win_event: WindowEvent::FocusLost,
            ..
        } if window_id == dialog => {
            *pressed = None;
        }
        Event::KeyDown {
            window_id,
            keycode,
            repeat: false,
            ..
        } if window_id == dialog => {
            return match keycode {
                Some(Keycode::Y) => Some(Choice::Quit),
                Some(Keycode::Escape | Keycode::N | Keycode::Return | Keycode::KpEnter) => {
                    Some(Choice::Cancel)
                }
                _ => None,
            };
        }
        Event::MouseButtonDown {
            window_id,
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } if window_id == dialog => {
            *pressed = button_at(x, y);
        }
        Event::MouseButtonUp {
            window_id,
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } if window_id == dialog => {
            return pressed
                .take()
                .filter(|choice| Some(*choice) == button_at(x, y));
        }
        // The original close request may generate a WindowEvent and multiple
        // Quit events. Only explicit input addressed to this dialog can quit.
        _ => {}
    }
    None
}

fn paint(canvas: &mut Canvas<Window>, font: &Font) -> Result<(), String> {
    canvas.set_draw_color(Color::RGB(25, 29, 36));
    canvas.clear();
    canvas.set_draw_color(Color::RGB(63, 71, 85));
    for choice in CHOICES {
        canvas.fill_rect(button(choice))?;
    }
    canvas.set_draw_color(Color::RGB(242, 245, 250));
    let mut points = Vec::new();
    for (size, text, origin) in [
        (22.0, TITLE, (24.0, 17.0)),
        (
            15.0,
            "Progress is kept at the last in-game save.",
            (24.0, 57.0),
        ),
        (15.0, "Cancel (Esc)", (36.0, 100.0)),
        (15.0, "Quit (Y)", (256.0, 100.0)),
    ] {
        font.draw(size, text, origin, None, TextAlignment::Left, |glyph| {
            let (left, top) = glyph.origin();
            let (width, height) = glyph.dimensions();
            for y in 0..height {
                for x in 0..width {
                    if glyph.pixel_at((x, y)) >= 0.5 {
                        points.push(Point::new(left as i32 + x, top as i32 + y));
                    }
                }
            }
        });
    }
    canvas.draw_points(points.as_slice())?;
    canvas.present();
    Ok(())
}

pub(super) fn confirm(
    owner: &Window,
    pump: &mut EventPump,
    controller_events: &mut Vec<Event>,
) -> Result<bool, String> {
    let mut bytes = Vec::new();
    let path = format!("{}/LiberationSans-Regular.ttf", paths::FONTS_DIR);
    paths::ResourceFile::open(&path)?
        .get()
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    let font = Font::from_vec(bytes).ok_or("could not read the bundled confirmation font")?;

    let (x, y) = owner.position();
    let (width, height) = owner.size();
    let window = owner
        .subsystem()
        .window(TITLE, WIDTH, HEIGHT)
        .position(
            x + (width as i32 - WIDTH as i32) / 2,
            y + (height as i32 - HEIGHT as i32) / 2,
        )
        .always_on_top()
        .build()
        .map_err(|err| err.to_string())?;
    // Keep drawing on the software renderer. The game's OpenGL context stays
    // attached to its original window.
    let mut canvas = window
        .into_canvas()
        .software()
        .build()
        .map_err(|err| err.to_string())?;
    paint(&mut canvas, &font)?;
    canvas.window_mut().raise();
    let dialog = canvas.window().id();
    echo!("[DSquit] Linux software confirmation opened; Quit/Y or Cancel/Esc");

    let mut pressed = None;
    loop {
        let Some(event) = pump.wait_event_timeout(250) else {
            continue;
        };
        if let Some(choice) = decision(&event, dialog, &mut pressed) {
            return Ok(choice == Choice::Quit);
        }
        match event {
            Event::Window {
                window_id,
                win_event: WindowEvent::Exposed,
                ..
            } if window_id == dialog => {
                paint(&mut canvas, &font)?;
            }
            Event::ControllerDeviceAdded { .. } | Event::ControllerDeviceRemoved { .. } => {
                controller_events.push(event);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl2::keyboard::Mod;

    const MAIN: u32 = 1;
    const DIALOG: u32 = 2;

    fn window_event(window_id: u32, win_event: WindowEvent) -> Event {
        Event::Window {
            timestamp: 0,
            window_id,
            win_event,
        }
    }

    fn key(window_id: u32, keycode: Keycode, repeat: bool) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id,
            keycode: Some(keycode),
            scancode: None,
            keymod: Mod::NOMOD,
            repeat,
        }
    }

    fn click(up: bool, x: i32, y: i32) -> Event {
        if up {
            Event::MouseButtonUp {
                timestamp: 0,
                window_id: DIALOG,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x,
                y,
            }
        } else {
            Event::MouseButtonDown {
                timestamp: 0,
                window_id: DIALOG,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x,
                y,
            }
        }
    }

    #[test]
    fn paired_close_events_never_confirm() {
        let mut pressed = None;
        for event in [
            window_event(MAIN, WindowEvent::Close),
            Event::Quit { timestamp: 1 },
            Event::Quit { timestamp: 2 },
        ] {
            assert_eq!(decision(&event, DIALOG, &mut pressed), None);
        }
        assert_eq!(
            decision(
                &window_event(DIALOG, WindowEvent::Close),
                DIALOG,
                &mut pressed
            ),
            Some(Choice::Cancel)
        );
    }

    #[test]
    fn keyboard_needs_fresh_input_for_the_dialog() {
        let mut pressed = None;
        let decide = |event: Event, state: &mut Option<Choice>| decision(&event, DIALOG, state);
        assert_eq!(decide(key(MAIN, Keycode::Y, false), &mut pressed), None);
        assert_eq!(decide(key(DIALOG, Keycode::Y, true), &mut pressed), None);
        assert_eq!(
            decide(key(DIALOG, Keycode::Y, false), &mut pressed),
            Some(Choice::Quit)
        );
        assert_eq!(
            decide(key(DIALOG, Keycode::Escape, false), &mut pressed),
            Some(Choice::Cancel)
        );
        assert_eq!(
            decide(key(DIALOG, Keycode::Return, false), &mut pressed),
            Some(Choice::Cancel)
        );
    }

    #[test]
    fn pointer_requires_matching_press_and_release() {
        let mut pressed = None;
        assert_eq!(decision(&click(true, 260, 112), DIALOG, &mut pressed), None);
        assert_eq!(decision(&click(false, 36, 112), DIALOG, &mut pressed), None);
        assert_eq!(decision(&click(true, 260, 112), DIALOG, &mut pressed), None);

        assert_eq!(
            decision(&click(false, 260, 112), DIALOG, &mut pressed),
            None
        );
        assert_eq!(
            decision(
                &window_event(DIALOG, WindowEvent::FocusLost),
                DIALOG,
                &mut pressed
            ),
            None
        );
        assert_eq!(decision(&click(true, 260, 112), DIALOG, &mut pressed), None);

        assert_eq!(
            decision(&click(false, 260, 112), DIALOG, &mut pressed),
            None
        );
        assert_eq!(
            decision(&click(true, 260, 112), DIALOG, &mut pressed),
            Some(Choice::Quit)
        );
        assert_eq!(decision(&click(false, 36, 112), DIALOG, &mut pressed), None);
        assert_eq!(
            decision(&click(true, 36, 112), DIALOG, &mut pressed),
            Some(Choice::Cancel)
        );
    }
}
