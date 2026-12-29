use toml::{Table, Value};

use crate::{Error, Result};

pub type Step = fn(&mut Table);

pub const MIGRATIONS: &[Step] = &[without_a_design];

const VERSION: &str = "version";
const FIRST: usize = 1;

pub const fn newest(steps: &[Step]) -> usize {
    FIRST + steps.len()
}

pub fn brought_up_to_date(mut settings: Table, steps: &[Step]) -> Result<Table> {
    let newest = newest(steps);

    let found = match settings.get(VERSION) {
        None => FIRST,
        Some(version) => version
            .as_integer()
            .and_then(|version| usize::try_from(version).ok())
            .filter(|version| *version >= FIRST)
            .ok_or(Error::NotAVersion)?,
    };

    if found > newest {
        return Err(Error::FromANewerVibeterm { found, newest });
    }

    for step in &steps[found - FIRST..] {
        step(&mut settings);
    }

    settings.insert(VERSION.to_owned(), Value::from(newest as i64));
    Ok(settings)
}

fn without_a_design(settings: &mut Table) {
    if let Some(window) = settings.get_mut("window").and_then(Value::as_table_mut) {
        window.remove("design");
    }
}

#[cfg(test)]
mod tests {
    use toml::Table;

    use super::{MIGRATIONS, Step, brought_up_to_date};
    use crate::Error;

    const RENAMED: Step = |settings| {
        if let Some(name) = settings.remove("colours") {
            settings.insert("theme".to_owned(), name);
        }
    };
    const ONE_LATER: &[Step] = &[RENAMED];

    fn table(text: &str) -> Table {
        text.parse().unwrap()
    }

    #[test]
    fn settings_of_an_older_version_keep_what_they_say() {
        let expected = table("version = 2\ntheme = \"mine\"");

        for older in [
            "colours = \"mine\"",
            "version = 1\ncolours = \"mine\"",
            "version = 2\ntheme = \"mine\"",
        ] {
            assert_eq!(
                brought_up_to_date(table(older), ONE_LATER).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn a_design_chosen_when_there_were_several_is_let_go_of() {
        let older = table("[window]\ndesign = \"rail\"\npadding = 4");

        assert_eq!(
            brought_up_to_date(older, MIGRATIONS).unwrap(),
            table("version = 2\n\n[window]\npadding = 4")
        );
    }

    #[test]
    fn settings_of_a_version_not_known_are_refused() {
        assert!(matches!(
            brought_up_to_date(table("version = 3"), ONE_LATER),
            Err(Error::FromANewerVibeterm {
                found: 3,
                newest: 2
            })
        ));

        for never in ["version = 0", "version = -1", "version = \"1\""] {
            assert!(matches!(
                brought_up_to_date(table(never), ONE_LATER),
                Err(Error::NotAVersion)
            ));
        }
    }
}
