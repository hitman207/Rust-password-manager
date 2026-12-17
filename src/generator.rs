use rand::{rngs::OsRng, seq::SliceRandom};

const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}";

#[derive(Clone, Debug, PartialEq)]
pub struct PasswordOptions {
    pub length: usize,
    pub uppercase: bool,
    pub lowercase: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        Self {
            length: 20,
            uppercase: true,
            lowercase: true,
            digits: true,
            symbols: true,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GeneratorError {
    #[error("select at least one character class")]
    NoClasses,
    #[error("length must be at least {min} for the selected classes")]
    TooShort { min: usize },
}

pub fn generate(opts: &PasswordOptions) -> Result<String, GeneratorError> {
    let mut classes: Vec<&[u8]> = Vec::new();
    if opts.uppercase {
        classes.push(UPPER);
    }
    if opts.lowercase {
        classes.push(LOWER);
    }
    if opts.digits {
        classes.push(DIGITS);
    }
    if opts.symbols {
        classes.push(SYMBOLS);
    }

    if classes.is_empty() {
        return Err(GeneratorError::NoClasses);
    }
    if opts.length < classes.len() {
        return Err(GeneratorError::TooShort {
            min: classes.len(),
        });
    }

    let mut rng = OsRng;
    let mut out: Vec<u8> = Vec::with_capacity(opts.length);
    for class in &classes {
        out.push(*class.choose(&mut rng).unwrap());
    }

    let combined: Vec<u8> = classes.iter().flat_map(|c| c.iter().copied()).collect();
    while out.len() < opts.length {
        out.push(*combined.choose(&mut rng).unwrap());
    }
    out.shuffle(&mut rng);

    Ok(String::from_utf8(out).expect("charset is ASCII"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_password_has_requested_length() {
        assert_eq!(generate(&PasswordOptions::default()).unwrap().len(), 20);
    }

    #[test]
    fn digits_only_contains_no_letters() {
        let o = PasswordOptions {
            length: 12,
            uppercase: false,
            lowercase: false,
            digits: true,
            symbols: false,
        };
        let p = generate(&o).unwrap();
        assert_eq!(p.len(), 12);
        assert!(p.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn each_enabled_class_is_represented() {
        let o = PasswordOptions::default();
        let p = generate(&o).unwrap();
        assert!(p.chars().any(|c| c.is_ascii_uppercase()));
        assert!(p.chars().any(|c| c.is_ascii_lowercase()));
        assert!(p.chars().any(|c| c.is_ascii_digit()));
        assert!(p
            .chars()
            .any(|c| "!@#$%^&*()-_=+[]{}".contains(c)));
    }

    #[test]
    fn disabled_classes_never_appear() {
        let o = PasswordOptions {
            length: 30,
            uppercase: false,
            lowercase: true,
            digits: false,
            symbols: false,
        };
        let p = generate(&o).unwrap();
        assert!(p.chars().all(|c| c.is_ascii_lowercase()));
    }

    #[test]
    fn invalid_options_are_rejected() {
        let none = PasswordOptions {
            length: 10,
            uppercase: false,
            lowercase: false,
            digits: false,
            symbols: false,
        };
        assert_eq!(generate(&none), Err(GeneratorError::NoClasses));
        let short = PasswordOptions {
            length: 2,
            uppercase: true,
            lowercase: true,
            digits: true,
            symbols: true,
        };
        assert_eq!(generate(&short), Err(GeneratorError::TooShort { min: 4 }));
    }
}
