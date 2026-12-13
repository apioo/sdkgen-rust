use std::sync::Arc;

use reqwest::header::{HeaderValue, ACCEPT};
use reqwest::{Method, RequestBuilder, Response};

use crate::{Authenticator, Error};

const USER_AGENT: &str = concat!("SDKgen/", env!("CARGO_PKG_VERSION"));

/// HTTP client which adds the authentication information to every request
#[derive(Clone)]
pub struct HttpClient {
    client: reqwest::Client,
    authenticator: Arc<Authenticator>,
}

impl HttpClient {
    pub fn new(authenticator: Authenticator) -> Result<Self, Error> {
        Ok(Self {
            client: reqwest::Client::builder().user_agent(USER_AGENT).build()?,
            authenticator: Arc::new(authenticator),
        })
    }

    pub fn authenticator(&self) -> &Authenticator {
        &self.authenticator
    }

    pub fn request(&self, method: Method, url: &str) -> RequestBuilder {
        self.client.request(method, url)
    }

    pub async fn execute(&self, builder: RequestBuilder) -> Result<Response, Error> {
        let mut request = builder.build()?;

        // an empty query would otherwise result in a trailing question mark
        if request.url().query() == Some("") {
            request.url_mut().set_query(None);
        }

        request
            .headers_mut()
            .entry(ACCEPT)
            .or_insert(HeaderValue::from_static("application/json"));

        self.authenticator.intercept(&self.client, &mut request).await?;

        Ok(self.client.execute(request).await?)
    }
}
