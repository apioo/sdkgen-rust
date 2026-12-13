use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::Error;

pub fn to_value<T: Serialize + ?Sized>(value: &T) -> Result<Value, Error> {
    serde_json::to_value(value).map_err(Error::Serialize)
}

pub fn parse_json<T: DeserializeOwned>(status: u16, body: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(body).map_err(|source| Error::Deserialize { status, source })
}

pub fn parse_form(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

#[derive(Clone, Debug)]
pub struct Parser {
    base_url: String,
}

impl Parser {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    pub fn url(&self, path: &str, parameters: &[(&str, Value)]) -> String {
        format!("{}/{}", self.base_url, substitute_parameters(path, parameters))
    }

    /// Builds the query parameters, the properties of all parameters listed in "struct_names" are added directly
    pub fn query(&self, parameters: &[(&str, Value)], struct_names: &[&str]) -> Vec<(String, String)> {
        let mut result = Vec::new();
        for (name, value) in parameters {
            match value {
                Value::Null => {}
                Value::Object(properties) if struct_names.contains(name) => {
                    for (key, property) in properties {
                        if !property.is_null() {
                            result.push((key.clone(), to_string(property)));
                        }
                    }
                }
                _ => result.push((name.to_string(), to_string(value))),
            }
        }

        result
    }
}

fn substitute_parameters(path: &str, parameters: &[(&str, Value)]) -> String {
    let parts: Vec<String> = path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let name = if let Some(name) = part.strip_prefix(':') {
                Some(name)
            } else if let Some(name) = part.strip_prefix('$') {
                name.split('<').next()
            } else {
                part.strip_prefix('{').and_then(|name| name.strip_suffix('}'))
            };

            match parameters.iter().find(|(key, _)| Some(*key) == name) {
                Some((_, value)) => encode_segment(&to_string(value)),
                None => part.to_string(),
            }
        })
        .collect();

    parts.join("/")
}

/// Percent encodes a value so that it can not change the structure of the path
fn encode_segment(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&byte) {
            result.push(byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }

    result
}

fn to_string(value: &Value) -> String {
    match value {
        Value::String(string) => string.clone(),
        Value::Bool(bool) => if *bool { "1" } else { "0" }.to_string(),
        Value::Number(number) => match number.as_f64() {
            // whole floats are written without a fraction i.e. "13" instead of "13.0"
            Some(float) if number.is_f64() => float.to_string(),
            _ => number.to_string(),
        },
        Value::Array(entries) => entries.iter().map(to_string).collect::<Vec<_>>().join(","),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn url() {
        let parser = Parser::new("https://api.acme.com/");
        let paths = ["/foo/:bar", "/foo/$bar<[0-9]+>", "/foo/$bar", "/foo/{bar}"];

        for path in paths {
            assert_eq!(parser.url(path, &[("bar", json!("foo"))]), "https://api.acme.com/foo/foo");
        }

        assert_eq!(parser.url("/foo/:bar", &[("bar", json!(1337))]), "https://api.acme.com/foo/1337");
        assert_eq!(parser.url("/foo/:bar", &[("bar", json!(true))]), "https://api.acme.com/foo/1");
        assert_eq!(parser.url("/foo/:bar", &[("bar", json!("a/b c?"))]), "https://api.acme.com/foo/a%2Fb%20c%3F");
    }

    #[test]
    fn query() {
        let parser = Parser::new("https://api.acme.com");
        let parameters = [
            ("null", Value::Null),
            ("float", json!(13.37)),
            ("false", json!(false)),
            ("args", json!({"name": "foo", "id": null})),
        ];

        let expect = [("float", "13.37"), ("false", "0"), ("name", "foo")]
            .map(|(key, value)| (key.to_string(), value.to_string()));

        assert_eq!(parser.query(&parameters, &["args"]), expect);
    }
}
