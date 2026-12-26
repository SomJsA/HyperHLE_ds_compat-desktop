//! Collect a shareable subset of the game's input diagnostics for one launch.
use std::io::{self, BufRead, Read, Write};

const LIMIT: usize = 128 * 1024;
const MAX_LINE: usize = 1024;
const CONTROLS: &[&str] = &[
    "W", "A", "S", "D", "Up", "Left", "Down", "Right", "E", "F", "C", "R", "X", "G", "B",
    "Z", "Q", "Num1", "Num2", "Num3", "Num4", "Num5", "Space", "Escape", "Return",
    "KpEnter", "LCtrl", "RCtrl", "LShift", "RShift", "LAlt", "RAlt", "LGui", "RGui", "F8", "Delete",
];

fn input_line(line: &str) -> Option<&str> {
    let line = line.trim_end();
    let line = line.strip_prefix("touchHLE::window: ").unwrap_or(line);
    if let Some(event) = line.strip_prefix("[DSinputTrace] key DOWN raw=")
        .or_else(|| line.strip_prefix("[DSinputTrace] key UP raw=")) {
        let relevant_key = |value: &str| value.strip_prefix("Some(")
            .and_then(|value| value.strip_suffix(')'))
            .is_some_and(|key| CONTROLS.contains(&key));
        let (key, scancode) = event.split_once(" scancode=")?;
        let scancode = scancode.split_whitespace().next()?;
        return (relevant_key(key) || relevant_key(scancode)).then_some(line);
    }
    [
        "[DSinputReport] ", "[DSinputTrace] window focus ", "[DSinputTrace] pad ",
        "[DSinputTrace] mouse ", "[DSdesktopR7] window=", "[DSstick] key ",
        "[DSstick] release ", "[DSpcMove] ", "[DSchapter-event] ",
        "[DSe] E pressed:", "[DSkey] ESC ", "[DSaim] right ", "[DSfire] native fire ",
        "[DSe] interact via engine:", "[DSe] no live interact region", "[DSe] native ",
        "[DShud] ", "[DSloadingUI] ", "[DSfocus] ", "[DSlook] ", "[DScapture] ",
        "[DSpad] LT ", "[DSpad] RT ", "[DSpad] RB ", "[DSpad] Start ", "[DSpad] Back ",
        "[DSpad] native aim ", "[DSpad] aim request ignored:", "[DSpad] aim enter ignored:",
        "[DSpad] A ->", "[DSpad] B ->", "[DSpad] X ->", "[DSpad] Y ->", "[DSpad] LB ->",
        "[DSfrontendInput] page state=", "[DSfrontendInput] keyboard ", "[DSfrontendInput] pad ",
        "Controller discovery: ", "New controller connected: ", "Warning: Controller disconnected: ",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
    .then_some(line)
}

pub(super) fn collect(mut source: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut written = 0;
    let mut skipping_line = false;
    let mut result = Ok(());
    let mut record = Vec::with_capacity(MAX_LINE);
    loop {
        record.clear();
        if (&mut source).take(MAX_LINE as u64).read_until(b'\n', &mut record)? == 0 {
            break;
        }
        let complete = record.ends_with(b"\n");
        if !skipping_line && complete && result.is_ok() && written < LIMIT {
            if let Some(line) = std::str::from_utf8(&record).ok().and_then(input_line) {
                if written + line.len() + 1 > LIMIT {
                    result = writeln!(output, "[Report size limit reached]");
                    written = LIMIT;
                } else {
                    result = writeln!(output, "{line}");
                    written += line.len() + 1;
                }
            }
        }
        // Keep draining after a long line, full report or disk error so the
        // diagnostic launcher cannot block the game while it writes stderr.
        skipping_line = !complete;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_known_controls_and_never_copies_unrelated_text() {
        let source = concat!(
            "[DSinputTrace] key DOWN raw=Some(W) scancode=Some(W)\n",
            "[DSinputTrace] key DOWN raw=Some(Comma) scancode=Some(A)\n",
            "[DSinputTrace] key DOWN raw=Some(J) scancode=Some(J)\n",
            "[DSinputTrace] window focus LOST\n",
            "[DSinputReport] native=true focused=false\n",
            "[DSpcMove] raw=(0.000,-2.000) native=(0.000,-1.000) dispatched=Some(true)\n",
            "[DSpad] native aim enter: 0 -> 1\n",
            "[DSloadingUI] confirm -> native release owner=0x1234\n",
            "touchHLE::window: [DSstick] release W -> stick (0.0,0.0)\n",
            "Loaded /Users/private/game.ipa\n",
        );
        let mut result = Vec::new();
        collect(source.as_bytes(), &mut result).unwrap();
        let result = String::from_utf8(result).unwrap();
        assert!(result.contains("raw=Some(W)"));
        assert!(result.contains("raw=Some(Comma) scancode=Some(A)"));
        assert!(result.contains("focus LOST"));
        assert!(result.contains("native=true focused=false"));
        assert!(result.contains("dispatched=Some(true)"));
        assert!(result.contains("native aim enter: 0 -> 1"));
        assert!(result.contains("confirm -> native release"));
        assert!(result.contains("[DSstick] release W"));
        assert!(!result.contains("raw=Some(J)") && !result.contains("/Users/private"));
    }

    #[test]
    fn drops_oversize_lines_and_keeps_draining_after_the_cap() {
        let mut source = "x".repeat(MAX_LINE) + "[DSpcMove] fake\n";
        source.push_str(&"[DSpcMove] actual\n".repeat(LIMIT / 10));
        let mut source = io::Cursor::new(source);
        let mut result = Vec::new();
        collect(&mut source, &mut result).unwrap();
        assert_eq!(source.position() as usize, source.get_ref().len());
        let result = String::from_utf8(result).unwrap();
        assert!(!result.contains("fake"));
        assert!(result.len() <= LIMIT + 32 && result.contains("size limit reached"));
    }
}
