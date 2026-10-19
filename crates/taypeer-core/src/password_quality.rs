//! Advisory assessment of entered passwords, independent of generator entropy and acceptance.

/// Maximum prefix inspected by the pinned estimator, measured in Unicode scalar values.
pub const MAX_ASSESSED_CHARACTERS: usize = 100;

/// A conservative advisory category; even a high result is not a security guarantee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordQuality {
    /// Common or readily guessed patterns.
    Low,
    /// More resistant to the estimator's guesses.
    Medium,
    /// The estimator's highest category.
    High,
}

/// Safe presentation data; contains neither password fragments nor attack-time predictions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasswordAssessment {
    /// Estimated category for the inspected prefix.
    pub quality: PasswordQuality,
    /// The password exceeds the estimator's inspected prefix.
    pub partial: bool,
}

/// Assess an exact entered password locally; an empty input has no displayed assessment.
///
/// This never validates, rejects, stores or normalizes a password. The caller must submit the
/// original input independently. Only the first [`MAX_ASSESSED_CHARACTERS`] characters are assessed.
pub fn assess_password(password: &str) -> Option<PasswordAssessment> {
    if password.is_empty() {
        return None;
    }
    let quality = match zxcvbn::zxcvbn(password, &[]).score() {
        zxcvbn::Score::Zero | zxcvbn::Score::One | zxcvbn::Score::Two => PasswordQuality::Low,
        zxcvbn::Score::Three => PasswordQuality::Medium,
        zxcvbn::Score::Four => PasswordQuality::High,
        // Unknown upstream categories must never imply a stronger password.
        _ => PasswordQuality::Low,
    };
    Some(PasswordAssessment {
        quality,
        partial: password.chars().nth(MAX_ASSESSED_CHARACTERS).is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_patterns_are_not_confused_with_generator_entropy() {
        assert_eq!(assess_password(""), None);
        for password in ["password", "P@ssw0rd1", "qwertyuiop", "1234567890"] {
            assert_eq!(
                assess_password(password).unwrap().quality,
                PasswordQuality::Low
            );
        }
        assert_eq!(
            assess_password("PUBLIC-7quartz!Fjord-91Violet?")
                .unwrap()
                .quality,
            PasswordQuality::High
        );
    }

    #[test]
    fn long_unicode_input_marks_the_estimator_limit_without_changing_input() {
        let password = "Ж".repeat(MAX_ASSESSED_CHARACTERS + 1);
        let original = password.clone();
        assert!(assess_password(&password).unwrap().partial);
        assert!(
            !assess_password(&"Ж".repeat(MAX_ASSESSED_CHARACTERS))
                .unwrap()
                .partial
        );
        assert!(password == original);
    }
}
