pub const AVATARS: u8 = 8;
const LONGEST: usize = 32;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Person {
    pub name: String,
    pub avatar: u8,
}

/// Names come from other laptops. Invisible and direction characters could make one look like another.
pub fn clean_name(name: &str) -> String {
    let visible: String = name.chars().filter(|c| !c.is_control() && !is_hidden(*c)).collect();
    let short: String = visible.trim().chars().take(LONGEST).collect();
    let short = short.trim_end();
    if short.is_empty() { "Unknown".into() } else { short.into() }
}

pub fn clean_avatar(avatar: u8) -> u8 {
    if avatar < AVATARS { avatar } else { 0 }
}

fn is_hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Andrea\u{202e}\n "), "Andrea");
        assert_eq!(clean_name("\u{200b}\t"), "Unknown");
        assert_eq!(clean_name(&"é".repeat(40)).chars().count(), 32);
        assert_eq!((clean_avatar(7), clean_avatar(8)), (7, 0));
    }
}
