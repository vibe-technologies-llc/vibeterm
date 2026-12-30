use super::{
    Around, Doing, Field, Panel, Shown,
    fields::{self, Control},
    matching,
};
use crate::{Aloud, Kind};

const SETTINGS: &str = "Settings";

impl Panel {
    pub fn aloud(&self, around: &Around<'_>) -> Aloud {
        let fields = self.fields(around);
        let label = |wanted: &str| {
            fields
                .iter()
                .find(|field| field.key == wanted)
                .map_or("", |field| field.label.as_ref())
        };

        match &self.doing {
            Some(Doing::Text { key, field }) => {
                return Aloud::of(Kind::Entry, SETTINGS, label(key)).holding(field.text.as_str());
            }

            Some(Doing::Chord { key }) => {
                return Aloud::of(Kind::Item, SETTINGS, label(key)).about("press the new keys");
            }

            Some(Doing::List { key, typed, at, .. }) => {
                let options = matching(around.told.families_for(key), &typed.text);
                let name = options.get(*at).map_or("Nothing found", |name| name);

                return Aloud::of(Kind::Item, label(key), name);
            }

            Some(Doing::Number { key, typed, .. }) => {
                return Aloud::of(Kind::Entry, SETTINGS, label(key)).holding(typed.text.as_str());
            }

            Some(Doing::Fonts) if !self.is_among_the_cards => {
                return Aloud::of(Kind::Entry, SETTINGS, "Search fonts")
                    .holding(self.fonts.text.as_str());
            }

            Some(Doing::Fonts) | None => {}
        }

        if let Some(field) = self.focused.and_then(|place| fields.get(place)) {
            return self.field_aloud(field, around);
        }

        let seeks = Aloud::of(Kind::Entry, SETTINGS, "Find a setting");

        match self.shown() {
            Shown::Found => seeks
                .holding(self.seek.text.as_str())
                .about(format!("{} found", fields.len())),
            shown => seeks.about(shown.name()),
        }
    }

    fn field_aloud(&self, field: &Field, around: &Around<'_>) -> Aloud {
        let within = field.section.name();
        let card = match &field.control {
            Control::Switch { is_on, .. } => {
                return Aloud::of(Kind::Switch { is_on: *is_on }, within, field.label.as_ref())
                    .about(field.needs.unwrap_or(&field.about));
            }

            Control::Items(items) if self.is_among_the_cards => {
                if let Some((item, is_on)) = items.get(self.card) {
                    return Aloud::of(Kind::Switch { is_on: *is_on }, &field.label, item.label())
                        .about(item.when().told());
                }

                None
            }

            Control::Button(name) => {
                return Aloud::of(Kind::Button, &field.label, *name)
                    .about(field.needs.unwrap_or(&field.about));
            }

            Control::Remove => {
                return Aloud::of(Kind::Button, &field.label, fields::REMOVE).about(&*field.about);
            }

            Control::Themes(names) if self.is_among_the_cards => names
                .get(self.card)
                .and_then(|name| around.told.themes.get(*name))
                .map(|(name, _)| name.as_str()),

            Control::Pick(options, _) if self.is_among_the_cards => {
                options.get(self.card).map(String::as_str)
            }

            _ => None,
        };

        match card {
            Some(card) => Aloud::of(Kind::Item, &field.label, card),
            None => Aloud::of(
                Kind::Item,
                within,
                format!("{}: {}", field.label, field.control.shown()),
            )
            .about(field.needs.unwrap_or(&field.about)),
        }
    }
}
