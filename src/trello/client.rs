use crate::auth::Authorization;

#[derive(Clone)]
pub struct TrelloClient {
    pub(super) consumer_key: String,
    pub(super) consumer_secret: String,
    pub(super) auth: Authorization,
    pub(super) client: reqwest::Client,
}

impl TrelloClient {
    pub fn new(consumer_key: String, consumer_secret: String, auth: Authorization) -> Self {
        Self {
            consumer_key,
            consumer_secret,
            auth,
            client: reqwest::Client::new(),
        }
    }

    pub(super) fn consumer_key(&self) -> &str {
        &self.consumer_key
    }

    pub(super) fn consumer_secret(&self) -> &str {
        &self.consumer_secret
    }

    pub(super) fn auth(&self) -> &Authorization {
        &self.auth
    }

    pub(super) fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trello_client_creation() {
        let auth = Authorization {
            token: "test_token".to_string(),
            token_secret: "test_secret".to_string(),
        };

        let client = TrelloClient::new(
            "consumer_key".to_string(),
            "consumer_secret".to_string(),
            auth,
        );

        assert_eq!(client.consumer_key(), "consumer_key");
        assert_eq!(client.consumer_secret(), "consumer_secret");
        assert_eq!(client.auth().token, "test_token");
        assert_eq!(client.auth().token_secret, "test_secret");
    }

    #[test]
    fn test_client_getters() {
        let auth = Authorization {
            token: "token123".to_string(),
            token_secret: "secret456".to_string(),
        };

        let client = TrelloClient::new("key123".to_string(), "secret789".to_string(), auth);

        assert_eq!(client.consumer_key(), "key123");
        assert_eq!(client.consumer_secret(), "secret789");
        assert_eq!(client.auth().token, "token123");
        assert_eq!(client.auth().token_secret, "secret456");
    }
}
