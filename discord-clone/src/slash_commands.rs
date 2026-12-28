//! Commands at the start of a message: `/shrug fine` is sent as
//! "fine ¯\_(ツ)_/¯".

#[derive(Debug, PartialEq)]
pub(crate) struct Command {
    /// What stands after the `/`.
    pub(crate) name: &'static str,
    /// What the message ends with instead.
    pub(crate) face: &'static str,
}

const COMMANDS: [Command; 3] = [
    Command { name: "shrug", face: r"¯\_(ツ)_/¯" },
    Command { name: "tableflip", face: "(╯°□°)╯︵ ┻━┻" },
    Command { name: "unflip", face: "┬─┬ノ( º _ ºノ)" },
];

/// The commands that `text` can become, if it is nothing but the beginning of
/// one.
pub(crate) fn beginning_with(text: &str) -> Vec<&'static Command> {
    match text.strip_prefix('/') {
        Some(word) => COMMANDS.iter().filter(|command| command.name.starts_with(word)).collect(),
        None => Vec::new(),
    }
}

/// The message that `text` stands for.
pub(crate) fn run(text: &str) -> String {
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    match COMMANDS.iter().find(|command| word.strip_prefix('/') == Some(command.name)) {
        // Messages are Markdown, where a `\` and a `_` mean something.
        Some(command) => {
            let face = command.face.replace('\\', r"\\").replace('_', r"\_");
            format!("{} {face}", rest.trim()).trim_start().to_string()
        }
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> {
        beginning_with(text).iter().map(|command| command.name).collect()
    }

    #[test]
    fn a_slash_that_starts_the_message_offers_commands() {
        assert_eq!(names("/"), ["shrug", "tableflip", "unflip"]);
        assert_eq!(names("/t"), ["tableflip"]);
        assert!(names("/t ").is_empty() && names("/tmp").is_empty() && names("a /t").is_empty() && names("").is_empty());
    }

    #[test]
    fn a_command_puts_its_face_after_the_message() {
        assert_eq!(run("/shrug"), r"¯\\\_(ツ)\_/¯");
        assert_eq!(run("/tableflip  that is it "), "that is it (╯°□°)╯︵ ┻━┻");
        assert_eq!(run("/tableflip\nno"), "no (╯°□°)╯︵ ┻━┻");
    }

    #[test]
    fn anything_else_is_sent_as_it_is() {
        for text in ["/shrugs", "/etc/hosts", "so /shrug", "/", ""] {
            assert_eq!(run(text), text);
        }
    }
}
