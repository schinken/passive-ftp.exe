//! Interactive command names, abbreviations, help and argument parsing.

/// An interactive command, in the order shown by `help`.
#[derive(Debug, PartialEq)]
pub struct CommandInfo {
    pub name: &'static str,
    help: &'static str,
    pub needs_connection: bool,
}

const fn command(name: &'static str, help: &'static str) -> CommandInfo {
    CommandInfo {
        name,
        help,
        needs_connection: false,
    }
}

const fn connected_command(name: &'static str, help: &'static str) -> CommandInfo {
    CommandInfo {
        needs_connection: true,
        ..command(name, help)
    }
}

const COMMANDS: &[CommandInfo] = &[
    command("!", "escape to the shell"),
    command("?", "print local help information"),
    connected_command("append", "append to a file"),
    command("ascii", "set ascii transfer type"),
    command("bell", "beep when command completed"),
    command("binary", "set binary transfer type"),
    command("bye", "terminate ftp session and exit"),
    connected_command("cd", "change remote working directory"),
    connected_command("close", "terminate ftp session"),
    connected_command("delete", "delete remote file"),
    command("debug", "toggle debugging mode"),
    connected_command("dir", "list contents of remote directory"),
    connected_command("disconnect", "terminate ftp session"),
    connected_command("get", "receive file"),
    command("glob", "toggle metacharacter expansion of local file names"),
    command("hash", "toggle printing `#' for each buffer transferred"),
    command("help", "print local help information"),
    command("lcd", "change local working directory"),
    connected_command("literal", "send arbitrary ftp command"),
    connected_command("ls", "nlist contents of remote directory"),
    connected_command("mdelete", "delete multiple files"),
    connected_command("mdir", "list contents of multiple remote directories"),
    connected_command("mget", "get multiple files"),
    connected_command("mkdir", "make directory on the remote machine"),
    connected_command("mls", "nlist contents of multiple remote directories"),
    connected_command("mput", "send multiple files"),
    command("open", "connect to remote ftp"),
    command("prompt", "force interactive prompting on multiple commands"),
    connected_command("put", "send one file"),
    connected_command("pwd", "print working directory on remote machine"),
    command("quit", "terminate ftp session and exit"),
    connected_command("quote", "send arbitrary ftp command"),
    connected_command("recv", "receive file"),
    connected_command("remotehelp", "get help from remote server"),
    connected_command("rename", "rename file"),
    connected_command("rmdir", "remove directory on the remote machine"),
    connected_command("send", "send one file"),
    command("status", "show current status"),
    command("trace", "toggle packet tracing"),
    command("type", "set file transfer type"),
    connected_command("user", "send new user information"),
    command("verbose", "toggle verbose mode"),
];

pub fn lookup(name: &str) -> Result<&'static CommandInfo, &'static str> {
    if let Some(c) = COMMANDS.iter().find(|c| c.name == name) {
        return Ok(c);
    }
    let mut hits = COMMANDS.iter().filter(|c| c.name.starts_with(name));
    match (hits.next(), hits.next()) {
        (Some(c), None) => Ok(c),
        (Some(_), Some(_)) => Err("Ambiguous command."),
        _ => Err("Invalid command."),
    }
}

pub fn help(arg: Option<&str>) {
    if let Some(name) = arg {
        match lookup(&name.to_lowercase()) {
            Ok(c) => println!("{:<16}{}", c.name, c.help),
            Err(_) => println!("Invalid help command {name}."),
        }
        return;
    }
    println!("Commands may be abbreviated.  Commands are:\n");
    let rows = COMMANDS.len().div_ceil(5);
    for row in 0..rows {
        let line: String = COMMANDS
            .iter()
            .skip(row)
            .step_by(rows)
            .map(|c| format!("{:<16}", c.name))
            .collect();
        println!("{}", line.trim_end());
    }
}

/// Splits on whitespace. Double quotes group words and preserve empty arguments.
#[must_use]
pub fn split_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => {
                if let Some(arg) = current.take() {
                    args.push(arg);
                }
            }
            c => current.get_or_insert_default().push(c),
        }
    }
    if let Some(arg) = current {
        args.push(arg);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_arguments() {
        assert_eq!(
            split_args(r#"put "C:\my file.txt"  x"#),
            ["put", r"C:\my file.txt", "x"]
        );
        assert_eq!(split_args(r#"a "" b"#), ["a", "", "b"]);
        assert_eq!(split_args(r#"  a" b "c   ""  "#), ["a b c", ""]);
    }

    #[test]
    fn command_abbreviations() {
        assert_eq!(lookup("bi").map(|c| c.name), Ok("binary"));
        assert_eq!(lookup("dir").map(|c| c.name), Ok("dir"));
        assert_eq!(lookup("d"), Err("Ambiguous command."));
        assert_eq!(lookup("xyz"), Err("Invalid command."));
    }

    #[test]
    fn connection_requirements() {
        for name in ["get", "recv", "disc", "quote", "literal"] {
            assert!(lookup(name).unwrap().needs_connection, "{name}");
        }
        for name in ["open", "help", "?", "status", "type"] {
            assert!(!lookup(name).unwrap().needs_connection, "{name}");
        }
    }
}
