pub mod create_group;
pub mod create_place;
pub mod create_universe;
pub mod list_groups;
pub mod list_places;
pub mod list_universes;
pub mod rename_place;
pub mod rename_universe;

use crate::api::RbxClient;

/// The confirmation question, prefixed with the credential that will answer
/// for it.
///
/// With the cookie, the account the session check identified, as before.
/// With a key, the key: rbx-core has no helper that names a key's owner, and
/// asking Roblox for one would be a request in front of every prompt. The flag
/// and variable are named instead, so a key left over in `RBX_API_KEY` from
/// another project is visible before anything is created with it.
pub(crate) async fn confirm_question(client: &RbxClient, question: &str) -> String {
    if client.uses_api_key() {
        return format!("{KEY_PREFIX}{}", lower_first(question));
    }
    let account = client.known_account().await;
    rbx_core::session::as_account(account.as_ref(), question)
}

const KEY_PREFIX: &str = "With the API key from --api-key / RBX_API_KEY: ";

/// `Create universe ...` -> `create universe ...`, under the rule
/// `rbx_core::session::as_account` applies: only an ordinary capitalised word
/// is lowered, so a question opening on a name or an acronym keeps it.
fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let rest = chars.as_str();
    let ordinary_word =
        first.is_ascii_uppercase() && rest.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    if ordinary_word {
        first.to_ascii_lowercase().to_string() + rest
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_keyed_prompt_names_the_key_rather_than_an_account() {
        let client = RbxClient::with_api_key("test-key", None);
        assert_eq!(
            confirm_question(&client, "Rename place 1 to 'Lobby'?").await,
            "With the API key from --api-key / RBX_API_KEY: rename place 1 to 'Lobby'?"
        );
    }

    #[tokio::test]
    async fn a_cookie_prompt_without_a_known_account_is_unchanged() {
        let client = RbxClient::new(None);
        assert_eq!(
            confirm_question(&client, "Rename place 1 to 'Lobby'?").await,
            "Rename place 1 to 'Lobby'?"
        );
    }
}
