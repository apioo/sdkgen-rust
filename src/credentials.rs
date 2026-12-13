use std::sync::Arc;

use crate::TokenStore;

#[derive(Clone)]
pub enum Credentials {
    Anonymous,
    HttpBasic {
        user_name: String,
        password: String,
    },
    HttpBearer {
        token: String,
    },
    ApiKey {
        token: String,
        name: String,
        /// Either "header" or "query"
        location: String,
    },
    OAuth2(OAuth2),
}

#[derive(Clone)]
pub struct OAuth2 {
    pub client_id: String,
    pub client_secret: String,
    pub token_url: String,
    pub authorization_url: String,
    pub token_store: Arc<dyn TokenStore>,
    pub scopes: Vec<String>,
}
