use laravel::model::{Model, ModelNotFound};
use serde_json::Value;

/// Load the model a key names.
///
/// # Errors
///
/// Fails with `ModelNotFound` when the row is gone.
pub async fn find<M: Model>(key: &Value) -> laravel::Result<M> {
    let key: M::Key = serde_json::from_value(key.clone())?;
    let shown = key.to_string();

    laravel::model::__query::<M>()
        .filter(M::META.key.eq(key))
        .first()
        .await?
        .ok_or_else(|| {
            ModelNotFound {
                model: M::META.name,
                key: Some(shown),
            }
            .into()
        })
}

/// `SendEmail` and `send_email` and `send-email` as `send_email`.
pub(crate) fn snake(name: &str) -> String {
    let mut snake = String::new();
    let mut previous_lower = false;

    for character in name.chars() {
        if character == '-' || character == ' ' {
            snake.push('_');
            previous_lower = false;
        } else if character.is_uppercase() {
            if previous_lower {
                snake.push('_');
            }

            snake.extend(character.to_lowercase());
            previous_lower = false;
        } else {
            snake.push(character);
            previous_lower = character.is_lowercase() || character.is_ascii_digit();
        }
    }

    snake
}

/// `send_email` and `send-email` and `SendEmail` as `SendEmail`.
pub(crate) fn pascal(name: &str) -> String {
    if !name.contains(['_', '-', ' ']) {
        let mut characters = name.chars();

        return characters
            .next()
            .map(|first| first.to_uppercase().collect::<String>() + characters.as_str())
            .unwrap_or_default();
    }

    name.split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut characters = word.chars();

            characters
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + characters.as_str())
                .unwrap_or_default()
        })
        .collect()
}
