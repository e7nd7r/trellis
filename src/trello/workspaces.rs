use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::Workspace;

use super::client::TrelloClient;

pub async fn get_workspaces(client: &TrelloClient) -> Result<Vec<Workspace>> {
    let secrets = reqwest_oauth1::Secrets::new(client.consumer_key(), client.consumer_secret());
    let token = secrets.token(&client.auth().token, &client.auth().token_secret);

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get("https://api.trello.com/1/members/me/organizations")
        .query(&[("fields", "all")])
        .send()
        .await?;

    let workspaces: Vec<Workspace> = resp.json().await?;
    Ok(workspaces)
}
