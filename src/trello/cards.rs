use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::Card;

use super::client::TrelloClient;

/// Get all cards for a list
pub async fn get_cards(client: &TrelloClient, list_id: &str) -> Result<Vec<Card>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/lists/{}/cards", list_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .send()
        .await?;

    let cards: Vec<Card> = resp.json().await?;
    Ok(cards)
}

/// Get a single card by ID
pub async fn get_card(client: &TrelloClient, card_id: &str) -> Result<Card> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/cards/{}", card_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read response body".to_string());
        return Err(color_eyre::eyre::eyre!(
            "API request failed with status {}: {}",
            status,
            body
        ));
    }

    let card: Card = resp.json().await?;
    Ok(card)
}

/// Get all cards for a board
pub async fn get_board_cards(client: &TrelloClient, board_id: &str) -> Result<Vec<Card>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/boards/{}/cards", board_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .send()
        .await?;

    let cards: Vec<Card> = resp.json().await?;
    Ok(cards)
}

/// Create a new card in a list
#[allow(clippy::too_many_arguments)]
pub async fn create_card(
    client: &TrelloClient,
    list_id: &str,
    name: &str,
    desc: Option<&str>,
    labels: Option<&Vec<String>>,
    pos: Option<&str>,
    start: Option<&str>,
    due: Option<&str>,
) -> Result<Card> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = "https://api.trello.com/1/cards";

    let mut params = vec![("idList", list_id.to_string()), ("name", name.to_string())];

    if let Some(d) = desc {
        params.push(("desc", d.to_string()));
    }
    if let Some(p) = pos {
        params.push(("pos", p.to_string()));
    }
    if let Some(lbls) = labels {
        params.push(("idLabels", lbls.join(",")));
    }
    if let Some(s) = start {
        params.push(("start", s.to_string()));
    }
    if let Some(d) = due {
        params.push(("due", d.to_string()));
    }

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .post(url)
        .query(&params)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read response body".to_string());
        return Err(color_eyre::eyre::eyre!(
            "Failed to create card (status {}): {}",
            status,
            body
        ));
    }

    let card: Card = resp.json().await?;
    Ok(card)
}

/// Update an existing card
#[allow(clippy::too_many_arguments)]
pub async fn update_card(
    client: &TrelloClient,
    card_id: &str,
    name: Option<&str>,
    desc: Option<&str>,
    id_list: Option<&str>,
    labels: Option<&Vec<String>>,
    start: Option<&str>,
    due: Option<&str>,
    due_complete: Option<bool>,
) -> Result<Card> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/cards/{}", card_id);

    let mut params = vec![];

    if let Some(n) = name {
        params.push(("name", n.to_string()));
    }
    if let Some(d) = desc {
        params.push(("desc", d.to_string()));
    }
    if let Some(list) = id_list {
        params.push(("idList", list.to_string()));
    }
    if let Some(lbls) = labels {
        params.push(("idLabels", lbls.join(",")));
    }
    if let Some(s) = start {
        params.push(("start", s.to_string()));
    }
    if let Some(d) = due {
        params.push(("due", d.to_string()));
    }
    if let Some(dc) = due_complete {
        params.push(("dueComplete", dc.to_string()));
    }

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .put(&url)
        .query(&params)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read response body".to_string());
        return Err(color_eyre::eyre::eyre!(
            "Failed to update card (status {}): {}",
            status,
            body
        ));
    }

    let card: Card = resp.json().await?;
    Ok(card)
}

/// Delete a card by ID
pub async fn delete_card(client: &TrelloClient, card_id: &str) -> Result<()> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/cards/{}", card_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .delete(&url)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read response body".to_string());
        return Err(color_eyre::eyre::eyre!(
            "Failed to delete card (status {}): {}",
            status,
            body
        ));
    }

    Ok(())
}
