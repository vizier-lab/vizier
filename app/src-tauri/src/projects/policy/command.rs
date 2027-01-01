//! Reads a command line as a POSIX shell would split it, far enough to say what it does. A line
//! this cannot read with certainty is unclear, and an unclear line asks under every preset.

use super::action::{Access, Action, Kind};
use crate::projects::path::{Guard, Place};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Word {
    text: String,
    /// Has an unquoted `*`, `?` or `[`: the shell puts file names in its place.
    glob: bool,
    /// Some of it was quoted, so it is no keyword and no assignment.
    quoted: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Simple {
    words: Vec<Word>,
    redirects: Vec<(Access, String)>,
}

type Unclear = &'static str;

const EXPANDS: Unclear = "it has a value that is only known once it runs";
const CONTROL: Unclear = "it has more than plain commands in it";
const RUNS_MORE: Unclear = "it runs code or another command that is given to it";

/// What the line does, command by command.
pub fn read(line: &str, place: &Place) -> Vec<Action> {
    let mut actions = parts(line, place);
    for action in &mut actions {
        action.line = Some(line.trim().into());
        // Where the line could not be taken apart, its words still say what it is about.
        if (action.words.is_empty() && action.access.is_none()) || cfg!(windows) || action.always.as_deref() == Some(&cannot_check(RUNS_MORE)) {
            action.person_only |= names_private(line, place);
            action.needs_request |= names_leaving(line);
        }
    }
    actions
}

/// The pieces of a line that may be a name, however it is quoted or nested.
fn pieces(line: &str) -> Vec<&str> {
    line.split(|c: char| c.is_whitespace() || "'\"`;|&()<>{}=,$".contains(c)).filter(|p| !p.is_empty()).collect()
}

fn names_private(line: &str, place: &Place) -> bool {
    pieces(line).into_iter().any(|piece| {
        let name = piece.rsplit('/').next().unwrap_or_default().to_lowercase();
        if RAISES.contains(&name.as_str()) || (name.starts_with(".env") && name != ".env.example") || (name.starts_with('.') && name.contains(['*', '?', '['])) {
            return true;
        }
        let found = place.find(piece);
        // Code is full of names such as `event.key`; only a file that is there holds anything.
        found.is_private() && (found.guard != Some(Guard::Secret) || found.path.exists())
    })
}

fn names_leaving(line: &str) -> bool {
    let pieces = pieces(line);
    pieces.iter().enumerate().any(|(at, piece)| {
        let program = program_of(piece);
        let next = pieces.get(at + 1).copied().unwrap_or_default();
        LEAVES.contains(&program.as_str()) || (program == "git" && next == "push") || PUBLISHES.iter().any(|(name, subs)| *name == program && subs.contains(&next))
    })
}

fn parts(line: &str, place: &Place) -> Vec<Action> {
    if line.trim().is_empty() {
        return vec![unclear(line, "there is nothing in it")];
    }
    if cfg!(windows) {
        // No splitting here: a line is only compared whole with the settings.
        return vec![whole(line)];
    }
    let simples = match split(line) {
        Ok(simples) => simples,
        Err(why) => return vec![unclear(line, why)],
    };
    if let [simple] = simples.as_slice()
        && let Some(action) = given_code(simple, line)
    {
        return vec![action];
    }
    let mut actions = vec![];
    for simple in simples {
        match actions_of(&simple, place) {
            Ok(found) => actions.extend(found),
            // Said of the whole line, since one part may change what the next one does.
            Err(why) => return vec![unclear(line, why)],
        }
    }
    actions
}

/// The words of a line that is one plain command, for a `shell` rule or a test command.
pub fn words(line: &str) -> Option<Vec<String>> {
    let simples = split(line).ok()?;
    let [simple] = simples.as_slice() else { return None };
    (simple.redirects.is_empty() && !simple.words.is_empty()).then(|| simple.words.iter().map(|w| w.text.clone()).collect())
}

fn unclear(line: &str, why: &str) -> Action {
    Action::command(vec![], line.into()).asking(Kind::Shell, cannot_check(why))
}

fn cannot_check(why: &str) -> String {
    let mut letters = why.chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    format!("{first}{}, so it can’t be checked first.", letters.as_str())
}

/// A shell or an interpreter alone on the line, with its code in the arguments: `node -e …`. Its
/// words are known though its code is not, so rules can be about them.
fn given_code(simple: &Simple, line: &str) -> Option<Action> {
    if !simple.redirects.is_empty() || simple.words.iter().any(|w| w.glob) {
        return None;
    }
    let texts: Vec<String> = simple.words.iter().map(|w| w.text.clone()).collect();
    let args: Vec<&str> = texts.get(1..)?.iter().map(String::as_str).collect();
    let program = program_of(&texts[0]);
    if !(SHELLS.contains(&program.as_str()) || interpreter(&program).is_some()) || runs_more(&program, &args) != Err(RUNS_MORE) {
        return None;
    }
    let offer = offer(&texts, |second| second.starts_with('-') || second == "eval");
    Some(Action { offer, ..Action::command(texts, line.into()).asking(Kind::Shell, cannot_check(RUNS_MORE)) })
}

fn program_of(word: &str) -> String {
    word.rsplit('/').next().unwrap_or_default().to_lowercase()
}

/// A word that means only itself in a rule.
pub fn is_plain(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:+@".contains(c))
}

/// `always:` and the first two words, where the second says enough to keep the rule narrow.
fn offer(words: &[String], says_enough: impl Fn(&str) -> bool) -> Option<String> {
    let [first, second, ..] = words else { return None };
    let named = second.chars().any(|c| c.is_ascii_alphabetic()) && second.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    (is_plain(first) && named && says_enough(second)).then(|| format!("always:{first} {second} *"))
}

fn whole(line: &str) -> Action {
    Action::command(line.split_whitespace().map(str::to_string).collect(), line.into())
}

fn split(line: &str) -> Result<Vec<Simple>, Unclear> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<Simple> = vec![];
    let mut simple = Simple::default();
    let mut word: Option<Word> = None;
    // The next word is where a redirect goes.
    let mut redirect: Option<Access> = None;
    let mut i = 0;

    fn end_word(word: &mut Option<Word>, simple: &mut Simple, redirect: &mut Option<Access>) -> Result<(), Unclear> {
        let Some(done) = word.take() else { return Ok(()) };
        match redirect.take() {
            Some(_) if done.glob => return Err(EXPANDS),
            Some(access) => simple.redirects.push((access, done.text)),
            None => simple.words.push(done),
        }
        Ok(())
    }

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        i += 1;
        match c {
            '\'' => {
                let end = chars[i..].iter().position(|c| *c == '\'').ok_or("its quotes are not closed")?;
                let word = word.get_or_insert_default();
                word.quoted = true;
                word.text.extend(&chars[i..i + end]);
                i += end + 1;
            }
            '"' => {
                let word = word.get_or_insert_default();
                word.quoted = true;
                loop {
                    let Some(&c) = chars.get(i) else { return Err("its quotes are not closed") };
                    i += 1;
                    match c {
                        '"' => break,
                        '$' | '`' => return Err(EXPANDS),
                        '\\' => {
                            let Some(&escaped) = chars.get(i) else { return Err("its quotes are not closed") };
                            i += 1;
                            match escaped {
                                '$' | '`' | '"' | '\\' => word.text.push(escaped),
                                '\n' => {}
                                other => word.text.extend(['\\', other]),
                            }
                        }
                        c => word.text.push(c),
                    }
                }
            }
            '\\' => match next {
                Some('\n') => i += 1,
                Some(escaped) => {
                    let word = word.get_or_insert_default();
                    word.quoted = true;
                    word.text.push(escaped);
                    i += 1;
                }
                None => return Err("it ends in the middle"),
            },
            '$' | '`' => return Err(EXPANDS),
            '(' | ')' => return Err(CONTROL),
            '{' | '}' => return Err(EXPANDS),
            '#' if word.is_none() => return Err("it has a comment in it"),
            ' ' | '\t' => end_word(&mut word, &mut simple, &mut redirect)?,
            '\r' => return Err(CONTROL),
            '\n' | ';' | '|' | '&' if !(c == '&' && next == Some('>')) => {
                end_word(&mut word, &mut simple, &mut redirect)?;
                if redirect.is_some() {
                    return Err("it ends in the middle");
                }
                // `&&`, `||` and `|&` are one separator; `;;` belongs to a `case`.
                match (c, next) {
                    ('&', Some('&')) | ('|', Some('|' | '&')) => i += 1,
                    (';', Some(';')) => return Err(CONTROL),
                    _ => {}
                }
                if !simple.words.is_empty() || !simple.redirects.is_empty() {
                    out.push(std::mem::take(&mut simple));
                }
            }
            '&' | '<' | '>' => {
                // `2>` says which stream, not a word of the command.
                if word.as_ref().is_some_and(|w| !w.quoted && w.text.chars().all(|c| c.is_ascii_digit())) {
                    word = None;
                }
                end_word(&mut word, &mut simple, &mut redirect)?;
                if redirect.is_some() {
                    return Err("it ends in the middle");
                }
                let arrow = if c == '&' { '>' } else { c };
                if c == '&' {
                    i += 1;
                }
                redirect = Some(if arrow == '<' { Access::Read } else { Access::Write });
                match (arrow, chars.get(i).copied()) {
                    ('<', Some('<')) => return Err("it has text of its own for the command to read"),
                    ('<', Some('>')) => {
                        redirect = Some(Access::Write);
                        i += 1;
                    }
                    ('>', Some('>' | '|')) => i += 1,
                    (_, Some('(')) => return Err(EXPANDS),
                    // `2>&1` goes to another stream; `>&name` to a file.
                    (_, Some('&')) => {
                        let rest: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit() || **c == '-').collect();
                        i += 1 + rest.len();
                        if !rest.is_empty() {
                            redirect = None;
                        }
                    }
                    _ => {}
                }
            }
            c => {
                let word = word.get_or_insert_default();
                word.glob |= matches!(c, '*' | '?' | '[');
                word.text.push(c);
            }
        }
    }
    end_word(&mut word, &mut simple, &mut redirect)?;
    if redirect.is_some() {
        return Err("it ends in the middle");
    }
    if !simple.words.is_empty() || !simple.redirects.is_empty() {
        out.push(simple);
    }
    Ok(out)
}

const KEYWORDS: &[&str] = &["if", "then", "elif", "else", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "function", "select", "time", "coproc", "[[", "!"];
/// Programs whose arguments are, or may be, another command.
const RUNNERS: &[&str] = &[
    "eval", "source", ".", "exec", "command", "builtin", "alias", "trap", "xargs", "parallel", "timeout", "gtimeout", "watch", "stdbuf", "setsid", "chroot", "script", "strace", "flock", "caffeinate", "busybox", "toybox", "unshare", "nsenter",
    "osascript", "at", "batch", "crontab", "launchctl", "systemctl", "entr",
];
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "pwsh", "powershell"];
const INTERPRETERS: &[(&str, &[&str])] = &[("python", &["-c"]), ("node", &["-e", "--eval", "-p", "--print"]), ("deno", &["eval"]), ("bun", &["-e", "--eval"]), ("ruby", &["-e"]), ("perl", &["-e", "-E"]), ("php", &["-r"])];
/// Programs that only read the files they name.
const READS: &[&str] = &["ls", "cat", "head", "tail", "wc", "stat", "file", "diff", "cmp", "grep", "rg", "du", "tree", "less", "more", "which", "realpath"];
const RAISES: &[&str] = &["sudo", "doas", "su", "pkexec", "runas"];
const LEAVES: &[&str] = &[
    "gh", "glab", "ssh", "scp", "sftp", "ftp", "telnet", "nc", "ncat", "netcat", "vercel", "netlify", "fly", "flyctl", "heroku", "wrangler", "kubectl", "helm", "terraform", "tofu", "pulumi", "aws", "gcloud", "az", "ansible", "ansible-playbook", "serverless", "sls",
    "cdk", "firebase", "railway", "doctl", "eb", "twine",
];
/// `(program, its first word)` that sends something out.
const PUBLISHES: &[(&str, &[&str])] = &[
    ("cargo", &["publish", "yank", "login", "owner"]),
    ("npm", &["publish", "unpublish", "login", "adduser", "deprecate"]),
    ("pnpm", &["publish"]),
    ("yarn", &["publish", "npm"]),
    ("bun", &["publish"]),
    ("gem", &["push", "yank"]),
    ("poetry", &["publish"]),
    ("uv", &["publish"]),
    ("docker", &["push", "login"]),
    ("podman", &["push", "login"]),
];
const DESTROYS: &[&str] = &["dd", "shred", "fdisk", "parted", "diskutil", "wipefs", "truncate"];
/// Git commands known not to need a question of their own. Anything else may be an alias, which
/// can run any program.
const GIT_PLAIN: &[&str] = &[
    "add", "am", "apply", "archive", "blame", "branch", "bundle", "cat-file", "check-ignore", "checkout", "cherry", "cherry-pick", "clone", "commit", "describe", "diff", "fetch", "for-each-ref", "format-patch", "fsck", "grep", "help", "init", "log", "ls-files",
    "ls-remote", "ls-tree", "merge", "merge-base", "mv", "name-rev", "notes", "pull", "range-diff", "rebase", "reflog", "remote", "reset", "restore", "rev-list", "rev-parse", "revert", "rm", "shortlog", "show", "show-ref", "stash", "status", "switch", "tag",
    "version", "whatchanged", "worktree", "write-tree",
];
/// A value set before the command that changes which program runs, or what it loads.
const STEERS: &[&str] = &["PATH", "IFS", "ENV", "BASH_ENV", "SHELLOPTS", "PAGER", "EDITOR", "VISUAL", "NODE_OPTIONS", "PYTHONSTARTUP", "PYTHONPATH", "PERL5OPT", "RUBYOPT", "RUSTC_WRAPPER", "RUSTC", "CARGO_BUILD_RUSTC_WRAPPER"];

fn assignment(word: &Word) -> Option<&str> {
    let (name, _) = word.text.split_once('=')?;
    let plain = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then_some(name)
}

fn actions_of(simple: &Simple, place: &Place) -> Result<Vec<Action>, Unclear> {
    let mut words = simple.words.as_slice();
    // What is only put in front of the command is looked through.
    while let Some(first) = words.first() {
        if let Some(name) = assignment(first) {
            if STEERS.contains(&name) || ["LD_", "DYLD_", "GIT_"].iter().any(|p| name.starts_with(p)) {
                return Err("it changes how the command is found or run");
            }
            words = &words[1..];
        } else if ["env", "nice", "nohup"].contains(&first.text.as_str()) {
            words = &words[1..];
            if words.first().is_some_and(|w| w.text.starts_with('-')) {
                return Err(RUNS_MORE);
            }
        } else if first.text == "time" && words.len() > 1 {
            words = &words[1..];
        } else {
            break;
        }
    }

    let mut actions = vec![];
    for (access, target) in &simple.redirects {
        if !is_stream(target) {
            actions.push(Action::path(&place.find(target), *access));
        }
    }
    let Some(first) = words.first() else { return Ok(actions) };
    if first.glob || (!first.quoted && KEYWORDS.contains(&first.text.as_str())) {
        return Err(CONTROL);
    }
    // `.e*` finds `.env`, whose name is nowhere in the line.
    if words.iter().any(|w| w.glob && w.text.rsplit('/').next().is_some_and(|name| name.starts_with('.'))) {
        return Err(EXPANDS);
    }

    let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
    let line = texts.join(" ");
    let program = program_of(&first.text);
    let args: Vec<&str> = texts[1..].iter().map(String::as_str).collect();
    runs_more(&program, &args)?;

    let command = Action::command(texts.clone(), line.clone());
    let asked = always(&program, &args)?;
    // The command may write what it names, so it is asked about as a change.
    let named: Vec<Action> = args.iter().filter(|a| !is_stream(a)).flat_map(|a| paths_in(a)).map(|text| place.find(text)).filter(|found| found.guard.is_some()).map(|found| Action::path(&found, Access::Write)).collect();
    let person_only = RAISES.contains(&program.as_str()) || named.iter().any(|a| a.person_only);
    let needs_request = matches!(asked, Some((Kind::External, _))) || (named.iter().any(|a| a.needs_request) && !READS.contains(&program.as_str()));
    let guarded = named.into_iter().next();
    let action = match (asked, guarded) {
        (Some((kind, why)), guarded) => {
            let offer = if kind == Kind::External { offer(&texts, |second| !second.starts_with('-')) } else { None };
            Action { offer, guarded: guarded.is_some(), ..command.asking(kind, format!("`{line}` {why}, so it asks first.")) }
        }
        (None, Some(Action { kind, always: Some(why), .. })) => Action { guarded: true, ..command.asking(kind, format!("In `{line}`: {why}")) },
        _ if program == "git" && git_command(&args).is_some_and(|(sub, _)| sub == "commit") => Action { kind: Kind::Commit, ..command },
        _ => command,
    };
    actions.push(Action { person_only, needs_request, ..action });
    Ok(actions)
}

fn is_stream(path: &str) -> bool {
    matches!(path, "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/stdin" | "/dev/tty" | "-")
}

/// The parts of an argument that may be a path.
fn paths_in(arg: &str) -> Vec<&str> {
    let mut out = vec![];
    if let Some((_, value)) = arg.split_once('=') {
        out.push(value);
    }
    if !arg.starts_with('-') {
        // An address is no path, though `https:` would read as a folder.
        if !arg.contains("://") {
            out.push(arg);
        }
    } else if !arg.starts_with("--") && let Some(at) = arg.find(['/', '~']) {
        // `-I/usr/include`
        out.push(&arg[at..]);
    }
    out.retain(|p| !p.is_empty() && !is_stream(p));
    out
}

/// The flags an interpreter takes code with.
fn interpreter(program: &str) -> Option<&'static [&'static str]> {
    let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    INTERPRETERS.iter().find(|(known, _)| *known == name).map(|(_, flags)| *flags)
}

fn runs_more(program: &str, args: &[&str]) -> Result<(), Unclear> {
    let has = |flags: &[&str]| args.iter().any(|a| flags.contains(a));
    if RUNNERS.contains(&program) {
        return Err(RUNS_MORE);
    }
    if SHELLS.contains(&program) && (args.is_empty() || args.iter().any(|a| *a == "-" || (a.starts_with('-') && !a.starts_with("--") && a.contains(['c', 's'])))) {
        return Err(RUNS_MORE);
    }
    if let Some(flags) = interpreter(program)
        && (args.is_empty() || has(&["-"]) || args.iter().any(|a| flags.iter().any(|f| a == f || (f.len() == 2 && !a.starts_with("--") && a.starts_with(f)))))
    {
        return Err(RUNS_MORE);
    }
    if program == "find" && args.iter().any(|a| ["-exec", "-ok", "-delete", "-fprint", "-fls"].iter().any(|f| a.starts_with(f))) {
        return Err(RUNS_MORE);
    }
    if program == "git" {
        let Some((sub, rest)) = git_command(args) else { return Err("git is started in an unusual way") };
        let runs = matches!((sub, rest.first().copied()), ("submodule", Some("foreach")) | ("bisect", Some("run")))
            || (sub == "rebase" && rest.iter().any(|a| *a == "-x" || a.starts_with("--exec")))
            || rest.iter().any(|a| a.starts_with("--upload-pack") || a.starts_with("--receive-pack") || a.starts_with("ext::"))
            || (sub == "grep" && rest.iter().any(|a| a.starts_with("-O") || a.starts_with("--open-files-in-pager")));
        if runs {
            return Err(RUNS_MORE);
        }
        if !GIT_PLAIN.contains(&sub) && !["push", "clean", "gc", "filter-branch", "update-ref", "send-email"].contains(&sub) {
            return Err("git may run something else under that name");
        }
    }
    Ok(())
}

/// Git's command and what follows it. None where an option before it changes what git runs.
fn git_command<'a>(args: &'a [&'a str]) -> Option<(&'a str, &'a [&'a str])> {
    let mut at = 0;
    loop {
        match *args.get(at)? {
            "-C" => at += 2,
            "--no-pager" | "-P" | "--no-optional-locks" | "--literal-pathspecs" => at += 1,
            "--version" => return Some(("version", &[])),
            "--help" | "-h" => return Some(("help", &[])),
            flag if flag.starts_with('-') => return None,
            sub => return Some((sub, &args[at + 1..])),
        }
    }
}

/// Whether a short flag is there, also within others: `-rf` has `r`.
fn flag(args: &[&str], short: char, long: &str) -> bool {
    args.iter().take_while(|a| **a != "--").any(|a| *a == long || (a.starts_with('-') && !a.starts_with("--") && a.contains(short)))
}

/// What asks under every preset, and why.
fn always(program: &str, args: &[&str]) -> Result<Option<(Kind, &'static str)>, Unclear> {
    const LEAVE: (Kind, &str) = (Kind::External, "reaches outside this computer");
    const DESTROY: (Kind, &str) = (Kind::Destructive, "deletes or discards things for good");
    let first = args.iter().find(|a| !a.starts_with('-')).copied().unwrap_or_default();
    if RAISES.contains(&program) {
        return Ok(Some((Kind::Shell, "asks for more rights on this computer")));
    }
    if LEAVES.contains(&program) || PUBLISHES.iter().any(|(name, subs)| *name == program && subs.contains(&first)) {
        return Ok(Some(LEAVE));
    }
    if DESTROYS.contains(&program) || program.starts_with("mkfs") {
        return Ok(Some(DESTROY));
    }
    Ok(match program {
        "rm" if flag(args, 'r', "--recursive") || flag(args, 'R', "--recursive") => Some(DESTROY),
        "rsync" if args.iter().any(|a| !a.starts_with('-') && a.contains(':')) => Some(LEAVE),
        "rsync" if args.iter().any(|a| a.starts_with("--del")) => Some(DESTROY),
        "curl" if args.iter().any(|a| ["-d", "-F", "-T", "--data", "--form", "--json", "--upload-file"].iter().any(|f| a.starts_with(f)) || ["-K", "--config"].contains(a)) || sends(args) => Some(LEAVE),
        "wget" if args.iter().any(|a| ["--post", "--body", "--method"].iter().any(|f| a.starts_with(f))) => Some(LEAVE),
        "git" => {
            let Some((sub, rest)) = git_command(args) else { return Err("git is started in an unusual way") };
            let has = |flags: &[&str]| rest.iter().any(|a| flags.contains(a));
            match sub {
                "push" | "send-email" => Some(LEAVE),
                "clean" | "gc" | "filter-branch" | "update-ref" => Some(DESTROY),
                "restore" if !has(&["--staged", "-S"]) || has(&["--worktree", "-W"]) => Some(DESTROY),
                "reset" if has(&["--hard", "--merge", "--keep"]) => Some(DESTROY),
                "checkout" if flag(rest, 'f', "--force") || has(&["--", "."]) => Some(DESTROY),
                "switch" if flag(rest, 'f', "--force") || has(&["--discard-changes"]) => Some(DESTROY),
                "branch" if flag(rest, 'D', "") || (flag(rest, 'd', "--delete") && flag(rest, 'f', "--force")) => Some(DESTROY),
                "stash" if has(&["drop", "clear"]) => Some(DESTROY),
                "reflog" if has(&["expire", "delete"]) => Some(DESTROY),
                "worktree" if has(&["remove"]) && flag(rest, 'f', "--force") => Some(DESTROY),
                "rm" if flag(rest, 'r', "") || flag(rest, 'f', "--force") => Some(DESTROY),
                _ => None,
            }
        }
        _ => None,
    })
}

/// Whether curl is told a method other than reading.
fn sends(args: &[&str]) -> bool {
    let method = args.iter().enumerate().find_map(|(i, a)| match *a {
        "-X" | "--request" => args.get(i + 1).copied(),
        a => a.strip_prefix("--request=").or_else(|| a.strip_prefix("-X")),
    });
    method.is_some_and(|m| !["GET", "HEAD"].contains(&m.to_uppercase().as_str()))
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    fn read_in(line: &str) -> Vec<Action> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".env"), "x").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        read(line, &Place::new(dir.path(), dir.path()).unwrap())
    }

    #[test]
    fn plain_commands() {
        for (line, targets) in [
            ("ls", vec!["ls"]),
            ("cargo test -p core && npm run build", vec!["cargo test -p core", "npm run build"]),
            ("a; b | c || d & e\nf", vec!["a", "b", "c", "d", "e", "f"]),
            ("echo 'a; rm -rf /' \"b && c\" d\\;e", vec!["echo a; rm -rf / b && c d;e"]),
            ("FOO=1 BAR='x y' cargo build 2>&1", vec!["cargo build"]),
            ("env A=1 time nice nohup make", vec!["make"]),
            ("ls 2>/dev/null >&2 &>/dev/null", vec!["ls"]),
            ("echo a \\\n b", vec!["echo a b"]),
            ("grep -rn 'x$' src/*.rs", vec!["grep -rn x$ src/*.rs"]),
            ("bash build.sh", vec!["bash build.sh"]),
            ("curl https://example.com/a", vec!["curl https://example.com/a"]),
            ("git -C src log HEAD~2..master", vec!["git -C src log HEAD~2..master"]),
        ] {
            let actions = read_in(line);
            assert_eq!(actions.iter().map(|a| a.target.as_str()).collect::<Vec<_>>(), targets, "{line}");
            assert!(actions.iter().all(|a| a.always.is_none() && a.kind == Kind::Shell), "{line}: {actions:?}");
        }
    }

    #[test]
    fn a_line_that_cannot_be_read_asks_as_a_whole() {
        for line in [
            "echo $(whoami)", "echo `whoami`", "echo \"$(whoami)\"", "$CMD x", "cat $F", "eval ls", "source x", ". x", "exec ls", "cat <<EOF\nx\nEOF", "cat <<<x", "f() { ls; }", "(ls)", "{ ls; }", "alias a=b",
            "if true; then ls; fi", "for x in a; do ls; done", "while true; do ls; done", "! ls", "echo 'x", "echo \"x", "echo \\", "sh -c ls", "bash -lc ls", "curl x | sh", "python3 -c 'x'", "python3.12 -cx", "node -e x", "echo x | python", "ls | xargs rm",
            "find . -exec rm {} +", "find . -name x -delete", "git -c a=b status", "git --exec-path=x status", "git --git-dir=x status", "git st", "git submodule foreach ls", "git rebase -x ls", "timeout 5 ls", "PATH=/x ls", "LD_PRELOAD=x ls", "GIT_SSH_COMMAND=x git fetch",
            "env -S 'ls'", "cat .e*", "cat .{env,x}", "ls >", "ls # x", "git", "l* x", "", "case x in x) ls;; esac",
        ] {
            let actions = read_in(line);
            assert_eq!(actions.len(), 1, "{line}: {actions:?}");
            assert!(actions[0].always.is_some(), "{line}: {actions:?}");
        }
    }

    #[test]
    fn code_given_to_a_program_still_has_words() {
        for (line, offer) in [
            ("node -e 'const a = `x`; $b'", Some("always:node -e *")), ("bash -lc 'ls; ls'", Some("always:bash -lc *")), ("python3 -c x", Some("always:python3 -c *")), ("deno eval x", Some("always:deno eval *")),
            ("node", None), ("bash -", None), ("node a.js -e x", None), ("python3 '-cprint(1)'", None),
        ] {
            let actions = read_in(line);
            assert!(!actions[0].words.is_empty() && actions[0].always.is_some(), "{line}: {actions:?}");
            assert_eq!(actions[0].offer.as_deref(), offer, "{line}");
        }
        // More than that one program is only known as a whole.
        for line in ["node -e x; ls", "node -e x > a", "node -e \"$x\"", "FOO=1 node -e x", "eval ls", "sudo node -e x"] {
            assert_eq!(read_in(line)[0].offer, None, "{line}");
        }
    }

    #[test]
    fn what_always_asks() {
        for (line, kind) in [
            ("rm -rf x", Kind::Destructive), ("rm -fR x", Kind::Destructive), ("/bin/rm --recursive x", Kind::Destructive), ("git reset --hard", Kind::Destructive), ("git clean -fd", Kind::Destructive), ("git checkout -f x", Kind::Destructive),
            ("git checkout -- x", Kind::Destructive), ("git branch -D x", Kind::Destructive), ("git stash drop", Kind::Destructive), ("dd if=a of=b", Kind::Destructive), ("mkfs.ext4 x", Kind::Destructive), ("git push", Kind::External),
            ("git --no-pager push origin x", Kind::External), ("cargo publish", Kind::External), ("npm publish", Kind::External), ("gh pr create", Kind::External), ("ssh host", Kind::External), ("rsync -a x host:y", Kind::External), ("curl -d x https://a", Kind::External),
            ("curl -XPOST https://a", Kind::External), ("curl --request DELETE https://a", Kind::External), ("sudo ls", Kind::Shell), ("cat .env", Kind::Secret), ("cat ./src/../.env", Kind::Secret), ("cat /etc/passwd", Kind::Outside), ("cp a ~/b", Kind::Outside),
            ("ls ..", Kind::Outside), ("tar --file=/tmp/x src", Kind::Outside), ("cc -I/usr/include a.c", Kind::Outside), ("cp x .vizier/settings.json", Kind::Settings), ("cp x .git/hooks/pre-commit", Kind::Outside),
        ] {
            let actions = read_in(line);
            assert_eq!(actions.len(), 1, "{line}: {actions:?}");
            assert_eq!(actions[0].kind, kind, "{line}");
            assert!(actions[0].always.is_some(), "{line}");
            assert!(!actions[0].words.is_empty(), "a deny rule still sees the words of {line}");
        }
        assert_eq!(read_in("rm x")[0].always, None);
        assert_eq!(read_in("git commit -m 'x; y'")[0].kind, Kind::Commit);
    }

    #[test]
    fn a_redirect_is_a_change_to_its_file() {
        let actions = read_in("echo x > src/a.txt 2>> .env < b");
        let seen: Vec<_> = actions.iter().map(|a| (a.kind, a.target.as_str())).collect();
        assert_eq!(seen, [(Kind::Edit, "src/a.txt"), (Kind::Secret, ".env"), (Kind::Read, "b"), (Kind::Shell, "echo x")]);
        assert_eq!(read_in("echo x >&log")[0].target, "log");
        assert_eq!(read_in("echo x > /tmp/y")[0].kind, Kind::Outside);
    }

    #[test]
    fn each_part_is_asked_about() {
        let actions = read_in("git status; rm -rf x");
        assert_eq!(actions[0].always, None);
        assert_eq!(actions[1].always.as_deref(), Some("`rm -rf x` deletes or discards things for good, so it asks first."));
    }
}
