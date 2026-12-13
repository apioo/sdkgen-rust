use crate::{Authenticator, Credentials, Error, HttpClient, Parser};

pub struct ClientAbstract {
    pub http_client: HttpClient,
    pub parser: Parser,
}

impl ClientAbstract {
    pub fn new(base_url: &str, credentials: Credentials) -> Result<Self, Error> {
        Self::with_version(base_url, credentials, None)
    }

    pub fn with_version(base_url: &str, credentials: Credentials, version: Option<&str>) -> Result<Self, Error> {
        Ok(Self {
            http_client: HttpClient::with_version(Authenticator::new(credentials), version)?,
            parser: Parser::new(base_url),
        })
    }
}

pub struct TagAbstract {
    pub http_client: HttpClient,
    pub parser: Parser,
}
