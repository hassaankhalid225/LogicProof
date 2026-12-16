//! Shared checks for user-edited text fields.

/// Maximum length of one text field, in bytes.
pub const MAX_TEXT_BYTES: usize = 4096;

/// Rejects input larger than `limit` bytes.
///
/// # Errors
/// One message.
pub fn ensure_size(text: &str, limit: usize) -> Result<(), Vec<String>> {
    if text.len() > limit {
        Err(vec![format!(
            "file is {} bytes; the limit is {limit} bytes",
            text.len()
        )])
    } else {
        Ok(())
    }
}

/// Appends an error if `value` is blank, too long or contains control characters other than
/// line breaks and tabs.
pub fn check_text(errors: &mut Vec<String>, field: &str, value: &str) {
    if value.trim().is_empty() {
        errors.push(format!(
            "{field}: must not be empty (omit the field instead)"
        ));
    } else if value.len() > MAX_TEXT_BYTES {
        errors.push(format!("{field}: longer than {MAX_TEXT_BYTES} bytes"));
    } else if value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        errors.push(format!("{field}: contains a control character"));
    }
}

/// As [`check_text`], for names and ids: no control characters at all.
pub fn check_name(errors: &mut Vec<String>, field: &str, value: &str) {
    if value.chars().any(char::is_control) {
        errors.push(format!("{field}: contains a control character"));
    } else {
        check_text(errors, field, value);
    }
}
