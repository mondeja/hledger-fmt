// Configuration environment variables, which are read at compile time and,
// with the `env` feature, at run time. Their invalid values make the build
// fail, from the build script, which includes this file, and the CLI exit
// with an error.

/// Names of the configuration environment variables, with the options of the
/// CLI that replace them
pub(crate) const CONFIGURATION_VARIABLES: [(&str, &str); 2] = [
    ("HLEDGER_FMT_ENTRY_SPACING", "entry-spacing"),
    ("HLEDGER_FMT_END_OF_LINE", "end-of-line"),
];

/// Message of the error of a value of a configuration environment variable,
/// if it is not valid. Empty values are valid, as they are ignored like the
/// variables that are not set.
pub(crate) fn invalid_configuration(name: &str, value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let expected = match name {
        // hledger needs two spaces between account names and amounts
        "HLEDGER_FMT_ENTRY_SPACING" if !value.parse::<usize>().is_ok_and(|spaces| spaces >= 2) => {
            "a number of spaces, 2 at least"
        }
        "HLEDGER_FMT_END_OF_LINE"
            if !["auto", "lf", "crlf"]
                .iter()
                .any(|valid| valid.eq_ignore_ascii_case(value)) =>
        {
            "'auto', 'lf' or 'crlf'"
        }
        _ => return None,
    };
    Some(format!(
        "Invalid value '{value}' of the environment variable {name}: expected {expected}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_configurations() {
        for (name, value, valid) in [
            ("HLEDGER_FMT_ENTRY_SPACING", "2", true),
            ("HLEDGER_FMT_ENTRY_SPACING", "10", true),
            ("HLEDGER_FMT_ENTRY_SPACING", "", true),
            ("HLEDGER_FMT_ENTRY_SPACING", "1", false),
            ("HLEDGER_FMT_ENTRY_SPACING", "0", false),
            ("HLEDGER_FMT_ENTRY_SPACING", "two", false),
            ("HLEDGER_FMT_END_OF_LINE", "auto", true),
            ("HLEDGER_FMT_END_OF_LINE", "CRLF", true),
            ("HLEDGER_FMT_END_OF_LINE", "Lf", true),
            ("HLEDGER_FMT_END_OF_LINE", "", true),
            ("HLEDGER_FMT_END_OF_LINE", "cr", false),
        ] {
            assert_eq!(
                invalid_configuration(name, value).is_none(),
                valid,
                "{name}={value}"
            );
        }
        assert_eq!(
            invalid_configuration("HLEDGER_FMT_ENTRY_SPACING", "1").unwrap(),
            "Invalid value '1' of the environment variable HLEDGER_FMT_ENTRY_SPACING: \
             expected a number of spaces, 2 at least."
        );
        assert!(CONFIGURATION_VARIABLES
            .iter()
            .all(|(name, _)| invalid_configuration(name, "?").is_some()));
    }
}
