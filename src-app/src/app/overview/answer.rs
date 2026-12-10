//! Answering a waiting session from its row: the choices its question
//! offers, read from the bottom of its screen. Pure - unit-tested.
//!
//! Claude Code draws a permission prompt as a numbered menu under its
//! question, and a digit picks a choice the way the phone picks it. The menu
//! is taken from the screen rather than from the transcript because the
//! screen is what the digit acts on: if the menu is not the last thing drawn,
//! a digit would land somewhere else, and no button is offered.
//!
//! A choice that lets the agent do something again without asking -
//! `Yes, and don't ask again …`, `Yes, and always allow access to …`,
//! `Yes, allow all edits during this session` - is never a button, and
//! neither is any yes that says more than `Yes`. It changes what the
//! agent may do from then on, and that is decided in the terminal, where the
//! whole sentence can be read.

/// One choice of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The digit that picks it.
    pub(crate) digit: char,
    pub(crate) label: String,
    /// Picking it leaves the agent waiting for what to do instead, which
    /// is typed in its terminal.
    pub(crate) then_type: bool,
}

/// A menu at the bottom of a screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Menu {
    /// The choices offered as buttons.
    pub(crate) choices: Vec<Choice>,
    /// The choices left to the terminal, by digit.
    pub(crate) kept: Vec<char>,
}

/// How many non-empty lines may follow a menu - its key hints - before it
/// no longer counts as the last thing on the screen.
const LINES_AFTER: usize = 3;

/// The menu at the bottom of `lines`, when there is one.
///
/// A menu is a run of lines numbered `1.`, `2.`, … in order, the highlighted
/// one marked with `❯`, with a long choice wrapped onto indented lines under
/// its number. Nothing but a few hint lines may follow it.
pub(crate) fn menu_at_bottom<S: AsRef<str>>(lines: &[S]) -> Option<Menu> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|line| line.as_ref())
        .filter(|line| !line.trim().is_empty())
        .collect();
    let last = lines.iter().rposition(|line| numbered(line).is_some())?;
    // The last choice's own wrapped lines come first under it; only what is
    // left after them are hint lines. Counting a wrapped line as a hint
    // would cut the choice's label short - and a label cut before
    // `ask again` would pass for an ordinary choice.
    let (_, _, last_column) = numbered(lines[last])?;
    let tail_end = lines[last + 1..]
        .iter()
        .position(|line| indent(line) < last_column)
        .map_or(lines.len(), |at| last + 1 + at);
    let hints = &lines[tail_end..];
    if hints.len() > LINES_AFTER || hints.iter().any(|line| numbered(line).is_some()) {
        return None;
    }
    // Walk up to the first choice, gathering wrapped lines into the choice
    // above them.
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut wrapped: Vec<&str> = Vec::new();
    let mut at = tail_end;
    while at > 0 {
        at -= 1;
        let line = lines[at];
        match numbered(line) {
            Some((n, label, column)) => {
                // A wrapped line starts under its choice's text; one that
                // does not is not part of this menu.
                if wrapped.iter().any(|more| indent(more) < column) {
                    return None;
                }
                let mut label = label.to_string();
                for more in wrapped.drain(..).rev() {
                    label.push(' ');
                    label.push_str(more.trim());
                }
                found.push((n, label));
                if n == 1 {
                    break;
                }
            }
            None if indent(line) >= 3 => wrapped.push(line),
            None => return None,
        }
    }
    found.reverse();
    let in_order = found
        .iter()
        .enumerate()
        .all(|(at, (n, _))| *n as usize == at + 1);
    if found.len() < 2 || !in_order || found.len() > 9 {
        return None;
    }
    let mut menu = Menu::default();
    for (n, label) in found {
        let digit = char::from_digit(n, 10)?;
        if grants_standing_leave(&label) {
            menu.kept.push(digit);
        } else {
            menu.choices.push(Choice {
                digit,
                then_type: label.to_lowercase().contains("tell claude"),
                label: clean_label(&label),
            });
        }
    }
    Some(menu)
}

/// `1. Yes` or `\u{276f} 1. Yes`: the number, the label, and the column the
/// label starts in, counted in characters.
fn numbered(line: &str) -> Option<(u32, &str, usize)> {
    let rest = line.trim_start();
    let rest = rest
        .strip_prefix('\u{276f}')
        .or_else(|| rest.strip_prefix('>'))
        .map_or(rest, str::trim_start);
    let dot = rest.find(". ")?;
    let n: u32 = rest[..dot].parse().ok()?;
    if !(1..=9).contains(&n) || dot != 1 {
        return None;
    }
    let label = rest[dot + 2..].trim_start();
    let column = line.chars().count() - label.chars().count();
    let label = label.trim_end();
    (!label.is_empty()).then_some((n, label, column))
}

/// Leading blanks, in characters.
fn indent(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// A choice that lets the agent go on without asking again: `Yes, and
/// don't ask again …`, `Yes, and always allow access to …`, `Yes, allow all
/// edits during this session`. Any yes that says more than `Yes` is taken
/// for one, so a wording this list has not seen stays in the terminal
/// rather than becoming a button.
fn grants_standing_leave(label: &str) -> bool {
    let label = label.to_lowercase().replace('\u{2019}', "'");
    let plain = clean_label(&label);
    let plain = plain.trim_end_matches(['.', '!']).trim();
    (plain.starts_with("yes") && plain != "yes")
        || label.contains("don't ask again")
        || label.contains("do not ask again")
        || label.contains("always allow")
        || label.contains("allow all")
}

/// The label without the key hint Claude Code adds to it: `(esc)`.
fn clean_label(label: &str) -> String {
    label
        .trim_end()
        .strip_suffix("(esc)")
        .map_or(label, str::trim_end)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits(menu: &Menu) -> Vec<char> {
        menu.choices.iter().map(|c| c.digit).collect()
    }

    #[test]
    fn a_permission_prompt_offers_yes_and_no_but_not_never_ask() {
        let screen = [
            " Bash command",
            "",
            "   pnpm test --filter=crdt",
            "   Run CRDT merge tests",
            "",
            " Do you want to proceed?",
            " \u{276f} 1. Yes",
            "   2. Yes, and don\u{2019}t ask again for pnpm test commands in",
            "      /Users/someone/Projects/topgun",
            "   3. No, and tell Claude what to do differently (esc)",
            "",
        ];
        let menu = menu_at_bottom(&screen).expect("a menu");
        assert_eq!(digits(&menu), ['1', '3']);
        assert_eq!(menu.choices[0].label, "Yes");
        assert_eq!(
            menu.choices[1].label,
            "No, and tell Claude what to do differently"
        );
        assert_eq!(menu.kept, ['2']);
        assert!(!menu.choices[0].then_type);
        assert!(menu.choices[1].then_type);
    }

    /// Claude Code 2.1.341's wording for a path outside the project, as it
    /// was read from a live session.
    #[test]
    fn always_allow_stays_in_the_terminal_too() {
        let screen = [
            " Do you want to proceed?",
            " \u{276f} 1. Yes",
            "   2. Yes, and always allow access to",
            "      /private/tmp/ov-test from this",
            "      project",
            "   3. No",
            "",
            " tab to amend \u{b7} esc to cancel",
        ];
        let menu = menu_at_bottom(&screen).expect("a menu");
        assert_eq!(digits(&menu), ['1', '3']);
        assert_eq!(menu.kept, ['2']);
        assert_eq!(menu.choices[1].label, "No");
    }

    /// A last choice wrapped across `don't` and `ask again` is still kept,
    /// and its wrapped lines are not taken for hints.
    #[test]
    fn a_wrapped_last_choice_keeps_its_whole_label() {
        let screen = [
            " Do you want to proceed?",
            " \u{276f} 1. Yes",
            "   2. No, and tell Claude what to do",
            "      differently (esc)",
            "   3. Yes, and don't",
            "      ask again for pnpm test commands",
            "      in this project",
            "",
            " enter to confirm \u{b7} esc to cancel",
        ];
        let menu = menu_at_bottom(&screen).expect("a menu");
        assert_eq!(digits(&menu), ['1', '2']);
        assert_eq!(menu.kept, ['3']);
        assert_eq!(
            menu.choices[1].label,
            "No, and tell Claude what to do differently"
        );
        assert!(menu.choices[1].then_type);
    }

    /// Claude Code's edit prompt: allowing every edit for the session is a
    /// standing leave too, and any wording of a yes beyond `Yes` is kept.
    #[test]
    fn any_yes_that_says_more_stays_in_the_terminal() {
        let screen = [
            " Do you want to make this edit to fold.rs?",
            " \u{276f} 1. Yes",
            "   2. Yes, allow all edits during this session (shift+tab)",
            "   3. No, and tell Claude what to do differently (esc)",
        ];
        let menu = menu_at_bottom(&screen).expect("a menu");
        assert_eq!(digits(&menu), ['1', '3']);
        assert_eq!(menu.kept, ['2']);
        let novel = [" \u{276f} 1. Yes", "   2. Yes, and stop asking", "   3. No"];
        assert_eq!(menu_at_bottom(&novel).expect("menu").kept, ['2']);
    }

    /// A line under a choice that does not start under its text is not part
    /// of the menu, and the whole menu is refused rather than guessed.
    #[test]
    fn a_line_out_of_the_choices_column_refuses_the_menu() {
        let screen = [
            " \u{276f} 1. Yes",
            "   2. Yes, and don't ask again for",
            "   pnpm test",
            "   3. No",
        ];
        assert_eq!(menu_at_bottom(&screen), None);
    }

    #[test]
    fn hint_lines_under_the_menu_are_allowed() {
        let screen = [
            " Do you want to make this edit?",
            " \u{276f} 1. Yes",
            "   2. No",
            "",
            " enter to confirm \u{b7} esc to cancel",
        ];
        assert_eq!(digits(&menu_at_bottom(&screen).expect("menu")), ['1', '2']);
    }

    #[test]
    fn a_menu_the_agent_has_moved_past_is_not_offered() {
        let screen = [
            " \u{276f} 1. Yes",
            "   2. No",
            "",
            "\u{25cf} Bash(pnpm test)",
            "  \u{23bf}  Running\u{2026}",
            "\u{25cf} Reading the results now.",
            "",
            "> ",
            "  ? for shortcuts",
        ];
        assert_eq!(menu_at_bottom(&screen), None);
    }

    #[test]
    fn a_numbered_list_in_an_answer_is_not_a_menu() {
        // Out of order, or a single item, is prose.
        assert_eq!(menu_at_bottom(&["  2. second", "  3. third"]), None);
        assert_eq!(menu_at_bottom(&["  1. only"]), None);
        // An unindented line between the numbers ends the run.
        assert_eq!(
            menu_at_bottom(&["  1. first", "Some text.", "  2. second"]),
            None
        );
    }

    #[test]
    fn a_screen_without_a_menu_has_none() {
        assert_eq!(menu_at_bottom(&["> ", "  ? for shortcuts"]), None);
        assert_eq!(menu_at_bottom::<&str>(&[]), None);
    }
}
