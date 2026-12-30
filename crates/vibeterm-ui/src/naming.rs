use crate::Host;

const HOME: &str = "~";
const BETWEEN: &str = " · ";
const CONNECT: [&str; 4] = ["ssh", "mosh", "et", "telnet"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name {
    pub what: String,
    pub folder: Option<String>,
    pub whole: String,
}

impl Name {
    pub fn of(title: &str, program: &str, host: &str) -> Self {
        let title = title.trim();
        let (what, folder) = parted(title, program, host);

        Self {
            whole: match folder {
                Some(folder) => format!("{what}{BETWEEN}{folder}"),
                None => what.to_owned(),
            },
            what: what.to_owned(),
            folder: folder.map(str::to_owned),
        }
    }

    pub fn beside(&self, host: &Host) -> Self {
        let what = match (self.what.split_once('@'), self.what.split_once(' ')) {
            (Some((who, on)), _) if !who.contains(' ') && host.is_called(on) => who,

            (_, Some((program, to)))
                if CONNECT.contains(&program)
                    && (to == host.whole
                        || host.is_called(to.rsplit_once('@').map_or(to, |(_, on)| on))) =>
            {
                program
            }

            _ => self.what.as_str(),
        };

        Self {
            what: what.to_owned(),
            ..self.clone()
        }
    }

    pub fn in_folder(self, folder: Option<&str>) -> Self {
        Self {
            folder: self.folder.or_else(|| {
                folder
                    .map(last_of)
                    .filter(|folder| !self.what.contains(folder))
                    .map(str::to_owned)
            }),
            ..self
        }
    }
}

fn parted<'a>(title: &'a str, program: &'a str, host: &str) -> (&'a str, Option<&'a str>) {
    if is_a_path(title) {
        return if program.is_empty() {
            (last_of(title), None)
        } else {
            (program, Some(last_of(title)))
        };
    }

    let of_a_prompt = title
        .split_once(':')
        .map(|(who, path)| (who, path.trim_start()))
        .filter(|(who, path)| who.contains('@') && !who.contains(' ') && is_a_path(path));

    if let Some((who, path)) = of_a_prompt {
        let is_here = who.split_once('@').is_some_and(|(_, on)| on == host);
        let what = if is_here && !program.is_empty() {
            program
        } else {
            who
        };

        return (what, Some(last_of(path)));
    }

    match title.rsplit_once(' ') {
        Some((what, path)) if is_a_path(path) => (what.trim_end(), Some(last_of(path))),
        _ => (title, None),
    }
}

fn is_a_path(text: &str) -> bool {
    text == HOME || text.starts_with('/') || text.starts_with("~/")
}

fn last_of(path: &str) -> &str {
    let last = path.trim_end_matches('/').rsplit('/').next();

    last.filter(|last| !last.is_empty()).unwrap_or("/")
}

#[cfg(test)]
mod tests {
    use super::Name;
    use crate::Host;

    fn named(title: &str) -> (String, Option<String>) {
        let Name { what, folder, .. } = Name::of(title, "fish", "here");

        (what, folder)
    }

    fn told(what: &str, folder: &str) -> (String, Option<String>) {
        (what.to_owned(), Some(folder.to_owned()))
    }

    #[test]
    fn a_title_that_is_a_path_says_the_shell_and_the_folder() {
        assert_eq!(named("/m/C/D/R/vibeterm"), told("fish", "vibeterm"));
        assert_eq!(named("~"), told("fish", "~"));
        assert_eq!(named("/"), told("fish", "/"));
        assert_eq!(Name::of("/a/b", "", "here").what, "b");
        assert_eq!(Name::of("/a/b", "fish", "here").whole, "fish · b");
    }

    #[test]
    fn a_command_with_its_path_says_the_command_and_the_folder() {
        assert_eq!(named("cargo /m/C/vibeterm/"), told("cargo", "vibeterm"));
        assert_eq!(named("nvim ~/notes"), told("nvim", "notes"));
    }

    #[test]
    fn a_prompt_of_this_host_says_the_shell_and_of_another_says_where() {
        assert_eq!(named("me@here: ~/code"), told("fish", "code"));
        assert_eq!(named("me@pi:/etc"), told("me@pi", "etc"));
    }

    #[test]
    fn a_name_beside_its_host_does_not_say_it_again() {
        let host = Host::of("box", "me@box").unwrap();

        for (title, wanted) in [
            ("ssh box", "ssh"),
            ("ssh me@box", "ssh"),
            ("me@box.lan: ~/code", "me"),
            ("me@pi:/etc", "me@pi"),
            ("vim box", "vim box"),
            ("claude · api", "claude · api"),
        ] {
            assert_eq!(Name::of(title, "fish", "here").beside(&host).what, wanted);
        }
    }

    #[test]
    fn a_title_of_a_programs_own_is_left_as_it_is() {
        for title in ["✳ Fix the and/or test", "claude · api", "a: b", ""] {
            assert_eq!(named(title), (title.to_owned(), None));
        }
    }

    #[test]
    fn a_folder_known_is_told_where_the_title_says_none() {
        let own = Name::of("Fix the tests", "fish", "here").in_folder(Some("/code/api"));
        let said = Name::of("Fix the api", "fish", "here").in_folder(Some("/code/api"));
        let parted = Name::of("/a/b", "fish", "here").in_folder(Some("/code/api"));

        assert_eq!(own.folder.as_deref(), Some("api"));
        assert_eq!(own.whole, "Fix the tests");
        assert_eq!(said.folder, None);
        assert_eq!(parted.folder.as_deref(), Some("b"));
    }
}
