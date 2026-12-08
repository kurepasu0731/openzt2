use std::io;

use openzt2_game_data::localization::{LocalizationFormatArgumentKind, LocalizationFormatToken};

pub(super) fn tokenize_blue_fang_localized_text_format(
    localized_text: &str,
) -> io::Result<Vec<LocalizationFormatToken>> {
    let mut tokens = Vec::new();
    let mut literal = String::new();
    let mut characters = localized_text.chars().peekable();
    let mut argument_index = 0_u16;
    while let Some(character) = characters.next() {
        if character != '%' {
            literal.push(character);
            continue;
        }
        let Some(mut specifier) = characters.next() else {
            literal.push('%');
            break;
        };
        if specifier == '%' {
            literal.push('%');
            continue;
        }
        // Original Japanese catalogues use %1s / %2s as one-based
        // argument positions, not printf field widths. Preserve reordered
        // and repeated references (e.g. the second subject before the first).
        if matches!(specifier, '1'..='9') {
            let mut lookahead = characters.clone();
            let mut digits = String::from(specifier);
            while lookahead.peek().is_some_and(|next| next.is_ascii_digit()) {
                digits.push(lookahead.next().expect("peeked digit"));
            }
            if lookahead.next() == Some('s') {
                let position = digits.parse::<u16>().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid localized argument position")
                })?;
                characters = lookahead;
                push_literal_if_present(&mut tokens, &mut literal);
                tokens.push(format_argument_token(position - 1, LocalizationFormatArgumentKind::Text)?);
                argument_index = argument_index.max(position);
                continue;
            }
        }
        if specifier.is_ascii_alphabetic() {
            let mut lookahead = characters.clone();
            while lookahead
                .peek()
                .is_some_and(|next| next.is_ascii_alphanumeric() || *next == '_')
            {
                lookahead.next();
            }
            // A single printf specifier followed by %% is not a named
            // argument: the original download progress uses "%d%%".
            let name_has_suffix = characters.clone().next().is_some_and(|next| next.is_ascii_alphanumeric() || next == '_');
            if name_has_suffix && lookahead.next() == Some('%') {
                characters = lookahead;
                push_literal_if_present(&mut tokens, &mut literal);
                tokens.push(format_argument_token(
                    argument_index,
                    LocalizationFormatArgumentKind::Text,
                )?);
                argument_index = argument_index.checked_add(1).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "too many format arguments")
                })?;
                continue;
            }
        }
        let mut authored = String::from("%");
        authored.push(specifier);
        while matches!(
            specifier,
            '0'..='9' | '.' | '+' | '-' | '#' | ' ' | 'l' | 'h'
        ) {
            let Some(next) = characters.next() else {
                literal.push_str(&authored);
                push_literal_if_present(&mut tokens, &mut literal);
                return Ok(tokens);
            };
            specifier = next;
            authored.push(specifier);
        }
        if !specifier.is_ascii_alphabetic() {
            literal.push_str(&authored);
            continue;
        }
        push_literal_if_present(&mut tokens, &mut literal);
        let argument_kind = match specifier {
            'd' | 'i' | 'u' => LocalizationFormatArgumentKind::Integer,
            'f' | 'g' => LocalizationFormatArgumentKind::Decimal,
            _ => LocalizationFormatArgumentKind::Text,
        };
        tokens.push(format_argument_token(argument_index, argument_kind)?);
        argument_index = argument_index.checked_add(1).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "too many format arguments")
        })?;
    }
    push_literal_if_present(&mut tokens, &mut literal);
    Ok(tokens)
}

fn format_argument_token(
    argument_index: u16,
    format_argument_kind: LocalizationFormatArgumentKind,
) -> io::Result<LocalizationFormatToken> {
    Ok(LocalizationFormatToken::Argument {
        format_argument_index: u8::try_from(argument_index).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "localized text contains more than 256 format arguments",
            )
        })?,
        format_argument_kind,
    })
}

fn push_literal_if_present(tokens: &mut Vec<LocalizationFormatToken>, literal: &mut String) {
    if !literal.is_empty() {
        tokens.push(LocalizationFormatToken::Literal(std::mem::take(literal)));
    }
}

#[cfg(test)]
mod classic_localized_format_tests {
    use super::*;

    #[test]
    fn japanese_text_after_literal_percent_is_not_an_argument() {
        let tokens = tokenize_blue_fang_localized_text_format("満足度100%です").unwrap();
        assert!(matches!(tokens.as_slice(), [LocalizationFormatToken::Literal(text)] if text == "満足度100%です"));
        let tokens = tokenize_blue_fang_localized_text_format("値%12").unwrap();
        assert!(matches!(tokens.as_slice(), [LocalizationFormatToken::Literal(text)] if text == "値%12"));
    }

    #[test]
    fn printf_progress_value_preserves_escaped_percent() {
        let tokens = tokenize_blue_fang_localized_text_format("%d%%").unwrap();
        assert!(matches!(tokens.as_slice(), [
            LocalizationFormatToken::Argument { format_argument_index: 0, format_argument_kind: LocalizationFormatArgumentKind::Integer },
            LocalizationFormatToken::Literal(text)
        ] if text == "%"));
        let tokens = tokenize_blue_fang_localized_text_format("%d / %d -- %d%%").unwrap();
        assert_eq!(tokens.iter().filter(|token| matches!(token, LocalizationFormatToken::Argument { format_argument_kind: LocalizationFormatArgumentKind::Integer, .. })).count(), 3);
        assert!(matches!(tokens.last(), Some(LocalizationFormatToken::Literal(text)) if text == "%"));
    }

    #[test]
    fn japanese_numbered_arguments_preserve_authored_order_and_repetition() {
        let tokens = tokenize_blue_fang_localized_text_format("%2sを使って%1sを作る（%2s）").unwrap();
        let arguments = tokens.iter().filter_map(|token| match token {
            LocalizationFormatToken::Argument { format_argument_index, format_argument_kind: LocalizationFormatArgumentKind::Text } => Some(*format_argument_index),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(arguments, [1, 0, 1]);
        assert!(tokenize_blue_fang_localized_text_format("%257s").is_err());
    }

    #[test]
    fn typed_format_and_named_replacement_remain_supported() {
        let tokens = tokenize_blue_fang_localized_text_format("%d頭 %animal%").unwrap();
        assert!(matches!(tokens.as_slice(), [
            LocalizationFormatToken::Argument { format_argument_index: 0, format_argument_kind: LocalizationFormatArgumentKind::Integer },
            LocalizationFormatToken::Literal(_),
            LocalizationFormatToken::Argument { format_argument_index: 1, format_argument_kind: LocalizationFormatArgumentKind::Text }
        ]));
    }
}
