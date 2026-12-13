use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderName, HeaderValue, AUTHORIZATION};
use reqwest::{Request, RequestBuilder, Url};

use crate::{AccessToken, Credentials, Error, OAuth2};

/// Number of seconds before the expiration at which an access token gets refreshed
const EXPIRE_THRESHOLD: i64 = 60 * 10;

pub struct Authenticator {
    credentials: Credentials,
}

impl Authenticator {
    pub fn new(credentials: Credentials) -> Self {
        Self { credentials }
    }

    /// Adds the authentication information to the request
    pub(crate) async fn intercept(&self, client: &reqwest::Client, request: &mut Request) -> Result<(), Error> {
        match &self.credentials {
            Credentials::Anonymous => {}
            Credentials::HttpBasic { user_name, password } => {
                let header = basic_header(client, user_name, password)?;
                request.headers_mut().insert(AUTHORIZATION, header);
            }
            Credentials::HttpBearer { token } => {
                request.headers_mut().insert(AUTHORIZATION, bearer_header(token)?);
            }
            Credentials::ApiKey { token, name, location } => {
                if location == "query" {
                    request.url_mut().query_pairs_mut().append_pair(name, token);
                } else {
                    let name = HeaderName::from_bytes(name.as_bytes())
                        .map_err(|_| Error::Authentication(format!("invalid header name: {name}")))?;
                    request.headers_mut().insert(name, header_value(token)?);
                }
            }
            Credentials::OAuth2(oauth2) => {
                let token = self.access_token(client, oauth2).await?;
                request.headers_mut().insert(AUTHORIZATION, bearer_header(&token)?);
            }
        }

        Ok(())
    }

    /// Returns the url to which a user needs to be redirected to start the authorization code flow
    pub fn build_redirect_url(&self, redirect_url: Option<&str>, scopes: &[String], state: Option<&str>) -> Result<String, Error> {
        let oauth2 = self.oauth2()?;
        let mut url = Url::parse(&oauth2.authorization_url)
            .map_err(|_| Error::Authentication("could not parse authorization url".to_string()))?;

        {
            let mut query = url.query_pairs_mut();
            query.append_pair("response_type", "code");
            query.append_pair("client_id", &oauth2.client_id);

            if let Some(redirect_url) = redirect_url {
                query.append_pair("redirect_uri", redirect_url);
            }

            let scopes = if scopes.is_empty() { &oauth2.scopes } else { scopes };
            if !scopes.is_empty() {
                query.append_pair("scope", &scopes.join(" "));
            }

            if let Some(state) = state {
                query.append_pair("state", state);
            }
        }

        Ok(url.to_string())
    }

    /// Obtains an access token using the code of the authorization code flow and persists it at the token store
    pub async fn fetch_access_token_by_code(&self, code: &str) -> Result<AccessToken, Error> {
        let params = [("grant_type", "authorization_code"), ("code", code)];

        self.request_token(&reqwest::Client::new(), self.oauth2()?, &params, None).await
    }

    /// Obtains an access token through the client credentials grant
    pub async fn fetch_access_token_by_client_credentials(&self) -> Result<AccessToken, Error> {
        self.client_credentials(&reqwest::Client::new(), self.oauth2()?).await
    }

    /// Obtains a new access token through a refresh token
    pub async fn fetch_access_token_by_refresh(&self, refresh_token: &str) -> Result<AccessToken, Error> {
        self.refresh(&reqwest::Client::new(), self.oauth2()?, refresh_token).await
    }

    fn oauth2(&self) -> Result<&OAuth2, Error> {
        match &self.credentials {
            Credentials::OAuth2(oauth2) => Ok(oauth2),
            _ => Err(Error::Authentication("the client does not use OAuth2 credentials".to_string())),
        }
    }

    async fn access_token(&self, client: &reqwest::Client, oauth2: &OAuth2) -> Result<String, Error> {
        if let Some(token) = oauth2.token_store.get() {
            // a token without lifetime does not expire
            if token.expires_in == 0 || token.expires_in > now() + EXPIRE_THRESHOLD {
                return Ok(token.access_token);
            }

            if let Some(refresh_token) = token.refresh_token.as_deref() {
                return Ok(self.refresh(client, oauth2, refresh_token).await?.access_token);
            }
        }

        Ok(self.client_credentials(client, oauth2).await?.access_token)
    }

    async fn refresh(&self, client: &reqwest::Client, oauth2: &OAuth2, refresh_token: &str) -> Result<AccessToken, Error> {
        let params = [("grant_type", "refresh_token"), ("refresh_token", refresh_token)];

        // the server may not issue a new refresh token, in this case we keep the current one
        self.request_token(client, oauth2, &params, Some(refresh_token)).await
    }

    async fn client_credentials(&self, client: &reqwest::Client, oauth2: &OAuth2) -> Result<AccessToken, Error> {
        let scope = oauth2.scopes.join(" ");
        let mut params = vec![("grant_type", "client_credentials")];
        if !scope.is_empty() {
            params.push(("scope", scope.as_str()));
        }

        self.request_token(client, oauth2, &params, None).await
    }

    async fn request_token(&self, client: &reqwest::Client, oauth2: &OAuth2, params: &[(&str, &str)], current_refresh_token: Option<&str>) -> Result<AccessToken, Error> {
        let response = client
            .post(&oauth2.token_url)
            .basic_auth(&oauth2.client_id, Some(&oauth2.client_secret))
            .header("Accept", "application/json")
            .form(params)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            return Err(Error::Authentication(format!("could not obtain access token, received status code: {status}")));
        }

        let mut token: AccessToken = response.json().await?;

        // a small value represents the duration in seconds, otherwise it is already a timestamp
        if token.expires_in > 0 && token.expires_in < 529_196_400 {
            token.expires_in += now();
        }

        if token.refresh_token.is_none() {
            token.refresh_token = current_refresh_token.map(String::from);
        }

        oauth2.token_store.persist(&token)?;

        Ok(token)
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn header_value(value: &str) -> Result<HeaderValue, Error> {
    let mut header = HeaderValue::from_str(value)
        .map_err(|_| Error::Authentication("credentials contain invalid characters".to_string()))?;
    header.set_sensitive(true);

    Ok(header)
}

fn bearer_header(token: &str) -> Result<HeaderValue, Error> {
    header_value(&format!("Bearer {token}"))
}

fn basic_header(client: &reqwest::Client, user_name: &str, password: &str) -> Result<HeaderValue, Error> {
    let builder: RequestBuilder = client.get("http://localhost").basic_auth(user_name, Some(password));

    builder
        .build()?
        .headers_mut()
        .remove(AUTHORIZATION)
        .ok_or_else(|| Error::Authentication("could not build basic authorization".to_string()))
}
