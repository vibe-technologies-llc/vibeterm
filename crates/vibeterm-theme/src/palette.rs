use vibeterm_core::Rgb;

const FIRST_OF_THE_CUBE: u8 = 16;
const FIRST_GREY: u8 = 232;
const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
const DARKEST_GREY: u8 = 8;
const STEP_BETWEEN_GREYS: u8 = 10;

pub fn beyond_the_named(index: u8) -> Rgb {
    if index >= FIRST_GREY {
        let grey = DARKEST_GREY + STEP_BETWEEN_GREYS * (index - FIRST_GREY);

        return Rgb::new(grey, grey, grey);
    }

    let place = usize::from(index.saturating_sub(FIRST_OF_THE_CUBE));
    let side = LEVELS.len();

    Rgb::new(
        LEVELS[place / (side * side) % side],
        LEVELS[place / side % side],
        LEVELS[place % side],
    )
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;

    use super::beyond_the_named;

    #[test]
    fn the_cube_and_the_greys_are_those_of_xterm() {
        assert_eq!(beyond_the_named(16), Rgb::new(0, 0, 0));
        assert_eq!(beyond_the_named(67), Rgb::new(95, 135, 175));
        assert_eq!(beyond_the_named(231), Rgb::new(255, 255, 255));
        assert_eq!(beyond_the_named(232), Rgb::new(8, 8, 8));
        assert_eq!(beyond_the_named(255), Rgb::new(238, 238, 238));
    }
}
