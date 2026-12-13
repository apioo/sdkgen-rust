use std::fmt;

type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

#[derive(Debug)]
pub enum Error {
    /// The server returned an error which is described by the specification, use "downcast_ref" to get the exception
    Api { status: u16, source: BoxError },
    /// The server returned a status code which is not described by the specification
    UnknownStatusCode(u16),
    /// The response body does not match the specification
    Deserialize { status: u16, source: serde_json::Error },
    Serialize(serde_json::Error),
    Authentication(String),
    TokenStore(String),
    Http(reqwest::Error),
}

impl Error {
    pub fn api<E: std::error::Error + Send + Sync + 'static>(status: u16, exception: E) -> Self {
        Error::Api { status, source: Box::new(exception) }
    }

    /// Returns the generated exception in case the error is of the provided type
    pub fn downcast_ref<E: std::error::Error + 'static>(&self) -> Option<&E> {
        match self {
            Error::Api { source, .. } => source.downcast_ref::<E>(),
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Api { source, .. } => source.fmt(f),
            Error::UnknownStatusCode(status) => write!(f, "The server returned an unknown status code: {status}"),
            Error::Deserialize { status, source } => write!(f, "Could not parse response with status code {status}: {source}"),
            Error::Serialize(source) => write!(f, "Could not serialize request: {source}"),
            Error::Authentication(message) => write!(f, "Authentication failed: {message}"),
            Error::TokenStore(message) => write!(f, "Token store failed: {message}"),
            Error::Http(source) => write!(f, "HTTP request failed: {source}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Api { source, .. } => Some(source.as_ref()),
            Error::Deserialize { source, .. } | Error::Serialize(source) => Some(source),
            Error::Http(source) => Some(source),
            _ => None,
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Error::Http(error)
    }
}
