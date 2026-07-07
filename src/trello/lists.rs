use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::List;

use super::client::TrelloClient;

/// Get all lists for a board
pub async fn get_lists(client: &TrelloClient, board_id: &str) -> Result<Vec<List>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/boards/{}/lists", board_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .send()
        .await?;

    let lists: Vec<List> = resp.json().await?;
    Ok(lists)
}
