//! JSON-RPC 2.0 envelopes and the newline-delimited codec.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    /// `None` only when the request couldn't be parsed at all.
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RpcError {}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    #[must_use]
    pub fn with_data(mut self, data: impl Serialize) -> Self {
        self.data = serde_json::to_value(data).ok();
        self
    }
}

const V: &str = "2.0";

impl Request {
    pub fn new(id: u64, method: impl Into<String>, params: impl Serialize) -> Self {
        Self {
            jsonrpc: V.into(),
            id,
            method: method.into(),
            params: serde_json::to_value(params).unwrap_or(Value::Null),
        }
    }
}

impl Notification {
    pub fn new(method: impl Into<String>, params: impl Serialize) -> Self {
        Self {
            jsonrpc: V.into(),
            method: method.into(),
            params: serde_json::to_value(params).unwrap_or(Value::Null),
        }
    }
}

impl Response {
    pub fn ok(id: u64, result: impl Serialize) -> Self {
        Self {
            jsonrpc: V.into(),
            id: Some(id),
            result: Some(serde_json::to_value(result).unwrap_or(Value::Null)),
            error: None,
        }
    }

    pub fn err(id: Option<u64>, error: RpcError) -> Self {
        Self {
            jsonrpc: V.into(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Anything that can arrive on the socket.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Request(Request),
    Notification(Notification),
    Response(Response),
}

#[derive(Deserialize)]
struct Raw {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: Option<String>,
    #[serde(default)]
    params: Value,
    result: Option<Value>,
    error: Option<RpcError>,
}

/// Serialize one message as a single line, ending in `\n`.
pub fn encode(msg: &impl Serialize) -> String {
    let mut line = serde_json::to_string(msg).expect("protocol types always serialize");
    line.push('\n');
    line
}

/// Parse one line. On failure, the error is what to send back in a response
/// with no id.
pub fn decode(line: &str) -> Result<Incoming, RpcError> {
    use crate::code::{INVALID_REQUEST, PARSE_ERROR};
    let raw: Raw = serde_json::from_str(line.trim_end())
        .map_err(|e| RpcError::new(PARSE_ERROR, format!("not valid JSON: {e}")))?;
    if raw.jsonrpc.as_deref() != Some(V) {
        return Err(RpcError::new(INVALID_REQUEST, "jsonrpc must be \"2.0\""));
    }
    let id =
        match &raw.id {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_u64().ok_or_else(|| {
                RpcError::new(INVALID_REQUEST, "id must be a non-negative integer")
            })?),
        };
    Ok(match (raw.method, id) {
        (Some(method), Some(id)) => Incoming::Request(Request {
            jsonrpc: V.into(),
            id,
            method,
            params: raw.params,
        }),
        (Some(method), None) => Incoming::Notification(Notification {
            jsonrpc: V.into(),
            method,
            params: raw.params,
        }),
        (None, id) => Incoming::Response(Response {
            jsonrpc: V.into(),
            id,
            result: raw.result,
            error: raw.error,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips() {
        let req = Request::new(7, "session.ping", json!({}));
        let line = encode(&req);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert_eq!(decode(&line).unwrap(), Incoming::Request(req));

        let n = Notification::new("run.delta", json!({"text": "hi\nthere"}));
        assert_eq!(decode(&encode(&n)).unwrap(), Incoming::Notification(n));

        let ok = Response::ok(7, json!({"pong": true}));
        assert_eq!(decode(&encode(&ok)).unwrap(), Incoming::Response(ok));

        let err = Response::err(Some(8), RpcError::new(2, "no such run"));
        assert_eq!(decode(&encode(&err)).unwrap(), Incoming::Response(err));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(decode("{nope").unwrap_err().code, crate::code::PARSE_ERROR);
        assert_eq!(
            decode(r#"{"jsonrpc":"1.0","id":1,"method":"x"}"#)
                .unwrap_err()
                .code,
            crate::code::INVALID_REQUEST
        );
        assert_eq!(
            decode(r#"{"jsonrpc":"2.0","id":"a","method":"x"}"#)
                .unwrap_err()
                .code,
            crate::code::INVALID_REQUEST
        );
    }
}
