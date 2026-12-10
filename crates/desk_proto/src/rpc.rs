//! JSON-RPC 2.0 messages, and how a [`DeskError`] travels as a JSON-RPC error.

use desk_model::{DeskError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
/// A request other than `hello` before `hello`.
pub const HELLO_FIRST: i64 = -32001;
/// A [`DeskError`]: its code and hint are in `data`.
pub const DESK_ERROR: i64 = -32000;

/// A message of either direction. Requests have an `id` and a `method`, answers an `id` and `result` or `error`, notifications a `method`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub jsonrpc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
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

impl Message {
    pub fn request(id: i64, method: &str, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id: Some(id),
            method: Some(method.into()),
            params: Some(params),
            result: None,
            error: None,
        }
    }

    pub fn notification(method: &str, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id: None,
            method: Some(method.into()),
            params: Some(params),
            result: None,
            error: None,
        }
    }

    pub fn answer(id: i64, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id: Some(id),
            method: None,
            params: None,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(id: Option<i64>, error: RpcError) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id,
            method: None,
            params: None,
            result: None,
            error: Some(error),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a message is always JSON")
    }
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// The error of a failed call, with the code and hint in `data`.
    pub fn from_desk(error: &DeskError) -> Self {
        Self {
            code: DESK_ERROR,
            message: error.message.clone(),
            data: Some(serde_json::json!({ "code": error.code, "recovery": error.recovery })),
        }
    }

    /// Back to a [`DeskError`]. Protocol-level errors (not found, invalid params) read as plain sentences with the closest code.
    pub fn to_desk(&self) -> DeskError {
        if self.code == DESK_ERROR {
            if let Some(data) = &self.data {
                if let Ok(code) = serde_json::from_value::<ErrorCode>(data["code"].clone()) {
                    let mut error = DeskError::new(code, self.message.clone());
                    if let Some(hint) = data["recovery"].as_str() {
                        error = error.with_recovery(hint);
                    }
                    return error;
                }
            }
            return DeskError::new(ErrorCode::Unknown, self.message.clone());
        }
        let code = match self.code {
            INVALID_PARAMS | INVALID_REQUEST | PARSE_ERROR => ErrorCode::InvalidInput,
            METHOD_NOT_FOUND | HELLO_FIRST => ErrorCode::Unsupported,
            _ => ErrorCode::Unknown,
        };
        DeskError::new(code, self.message.clone())
    }
}
