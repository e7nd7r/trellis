use std::collections::HashMap;

use color_eyre::Result;
use reqwest_oauth1::{OAuthClientProvider, TokenReaderFuture};
use tiny_http::{Response, Server};

#[derive(Debug, Clone)]
pub struct Authorization {
    pub token: String,
    pub token_secret: String,
}

#[derive(Debug)]
pub struct App {
    pub name: String,
    pub consumer_key: String,
    pub consumer_secret: String,
}

#[derive(Debug)]
pub struct OauthEndpoints {
    pub access_token: String,
    pub authorize: String,
    pub req_token: String,
}

#[derive(Debug)]
pub struct Authenticator {
    app: App,
    endpoints: OauthEndpoints,
    expiration: String,
    scope: String,
}

impl Authenticator {
    pub fn new(app: App, endpoints: OauthEndpoints, expiration: String, scope: String) -> Self {
        Self {
            app,
            endpoints,
            expiration,
            scope,
        }
    }

    pub async fn get_authorization(&self) -> Result<Authorization> {
        let client = reqwest::Client::new();
        let secrets =
            reqwest_oauth1::Secrets::new(&self.app.consumer_key, &self.app.consumer_secret);

        let resp = client
            .oauth1(secrets.clone())
            .post(&self.endpoints.req_token)
            .query(&[("oauth_callback", "http://localhost:8383")])
            .send()
            .parse_oauth_token()
            .await?;

        let authorize_url = format!(
            "{}?oauth_token={}&name={}&scope={}&expiration={}",
            &self.endpoints.authorize,
            resp.oauth_token,
            &self.app.name,
            &self.scope,
            &self.expiration,
        );

        webbrowser::open(&authorize_url)?;

        let server = Server::http("0.0.0.0:8383").expect("Error intilizing server");

        println!("Waiting for Trello callback.");

        let request = server.recv()?;
        let url = request.url();
        let query = url.split_once('?').map(|x| x.1).unwrap_or("");

        let qparams = parse_query(query);

        let oauth_verifier = qparams.get("oauth_verifier").map(|s| s.to_owned());

        let response = Response::from_string("Authorization succeded. You can close this tab.");

        request.respond(response)?;

        let token = secrets.token(resp.oauth_token, resp.oauth_token_secret);

        let client = reqwest::Client::new();

        let resp = client
            .oauth1(token)
            .get(&self.endpoints.access_token)
            .query(&[("oauth_verifier", oauth_verifier)])
            .send()
            .parse_oauth_token()
            .await?;

        Ok(Authorization {
            token: resp.oauth_token,
            token_secret: resp.oauth_token_secret,
        })
    }
}

fn parse_query(query: &str) -> HashMap<String, String> {
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}
