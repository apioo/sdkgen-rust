//! The behaviour which is tested here is identical in all SDKgen client libraries

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use sdkgen::{ClientAbstract, Credentials, MemoryTokenStore, Method, OAuth2, Parser, Value};

/// Starts a server which answers with the given bodies and records all requests, the last body is repeated
fn server(status: u16, bodies: &'static [&'static str]) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();

    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let length = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..length]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let expected = head
                        .lines()
                        .filter_map(|line| line.to_lowercase().strip_prefix("content-length: ").and_then(|value| value.parse::<usize>().ok()))
                        .next()
                        .unwrap_or(0);
                    if body.len() >= expected {
                        break;
                    }
                }
                if length == 0 {
                    break;
                }
            }

            let index = {
                let mut requests = recorded.lock().unwrap();
                requests.push(String::from_utf8_lossy(&request).to_string());
                requests.len().min(bodies.len()) - 1
            };

            let body = bodies[index];
            write!(stream, "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });

    (url, requests)
}

fn oauth2(url: &str) -> Credentials {
    Credentials::OAuth2(OAuth2 {
        client_id: "id".to_string(),
        client_secret: "secret".to_string(),
        token_url: format!("{url}/token"),
        authorization_url: format!("{url}/auth?tenant=1"),
        token_store: Arc::new(MemoryTokenStore::new()),
        scopes: vec!["a".to_string(), "b".to_string()],
    })
}

async fn get(client: &ClientAbstract, url: &str) -> Result<(), sdkgen::Error> {
    client.http_client.execute(client.http_client.request(Method::GET, url)).await?;
    Ok(())
}

#[test]
fn query() {
    let parser = Parser::new("https://api.acme.com");
    let parameters = [
        ("float", Value::from(13.0)),
        ("list", Value::from(vec!["a", "b"])),
        ("empty", Value::from("")),
        ("missing", Value::Null),
    ];

    let expected: Vec<(String, String)> = [("float", "13"), ("list", "a,b"), ("empty", "")]
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();

    assert_eq!(parser.query(&parameters, &[]), expected);
}

#[tokio::test]
async fn redirect_url_uses_the_configured_scopes() {
    let client = ClientAbstract::new("https://api.acme.com", oauth2("https://api.acme.com")).unwrap();
    let url = client.http_client.authenticator().build_redirect_url(None, &[], None).unwrap();

    assert_eq!(url, "https://api.acme.com/auth?tenant=1&response_type=code&client_id=id&scope=a+b");
}

#[tokio::test]
async fn token_without_lifetime_is_reused() {
    let (url, requests) = server(200, &[r#"{"access_token":"first"}"#]);
    let client = ClientAbstract::new(&url, oauth2(&url)).unwrap();

    get(&client, &url).await.unwrap();
    get(&client, &url).await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.iter().filter(|request| request.starts_with("POST /token")).count(), 1);
}

#[tokio::test]
async fn refresh_keeps_the_refresh_token() {
    let (url, requests) = server(200, &[r#"{"access_token":"first","refresh_token":"refresh","expires_in":60}"#, "{}", r#"{"access_token":"second","expires_in":60}"#, "{}", r#"{"access_token":"third","expires_in":3600}"#, "{}"]);
    let client = ClientAbstract::new(&url, oauth2(&url)).unwrap();

    for _ in 0..3 {
        get(&client, &url).await.unwrap();
    }

    let requests = requests.lock().unwrap();
    assert!(requests[2].contains("grant_type=refresh_token&refresh_token=refresh"));
    assert!(requests[3].to_lowercase().contains("authorization: bearer second"));
    // the server issued no new refresh token so the current one is used again
    assert!(requests[4].contains("grant_type=refresh_token&refresh_token=refresh"));
}

#[tokio::test]
async fn token_error() {
    let (url, _) = server(500, &["<html>"]);
    let client = ClientAbstract::new(&url, oauth2(&url)).unwrap();

    let error = get(&client, &url).await.unwrap_err();

    assert!(matches!(error, sdkgen::Error::Authentication(_)), "{error}");
}

#[tokio::test]
async fn accept_and_user_agent() {
    let (url, requests) = server(200, &["{}"]);
    let client = ClientAbstract::with_version(&url, Credentials::Anonymous, Some("1.0")).unwrap();

    client.http_client.execute(client.http_client.request(Method::GET, &url).header("Accept", "text/plain")).await.unwrap();

    let request = requests.lock().unwrap()[0].to_lowercase();
    assert_eq!(request.matches("accept: ").count(), 1);
    assert!(request.contains("accept: text/plain"));
    assert!(request.contains("user-agent: sdkgen/1.0\r\n"));
}
