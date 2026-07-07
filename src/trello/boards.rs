use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::{Board, Label};

use super::client::TrelloClient;

pub async fn get_board(client: &TrelloClient, board_id: &str) -> Result<Board> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/boards/{}", board_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .query(&[("fields", "id,name,desc,closed,url,idOrganization")])
        .send()
        .await?;

    let board: Board = resp.json().await?;
    Ok(board)
}

pub async fn get_boards(client: &TrelloClient, workspace_id: &str) -> Result<Vec<Board>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!(
        "https://api.trello.com/1/organizations/{}/boards",
        workspace_id
    );

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .query(&[("fields", "id,name,desc,closed,url,idOrganization")])
        .send()
        .await?;

    let boards: Vec<Board> = resp.json().await?;
    Ok(boards)
}

pub async fn get_board_labels(client: &TrelloClient, board_id: &str) -> Result<Vec<Label>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let url = format!("https://api.trello.com/1/boards/{}/labels", board_id);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .send()
        .await?;

    let labels: Vec<Label> = resp.json().await?;
    Ok(labels)
}
