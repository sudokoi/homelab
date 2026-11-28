use gloo_net::http::{Request, Response};
use homelab_model::ApiError;
use serde::{Serialize, de::DeserializeOwned};

pub fn error(message: impl Into<String>) -> ApiError {
    ApiError {
        message: message.into(),
        kind: "error".into(),
        fingerprint: None,
    }
}

async fn decode<T: DeserializeOwned>(response: Response) -> Result<T, ApiError> {
    if response.ok() {
        response
            .json()
            .await
            .map_err(|_| error("The controller returned an invalid response."))
    } else {
        Err(response.json::<ApiError>().await.unwrap_or_else(|_| {
            error(format!(
                "The controller returned HTTP {}.",
                response.status()
            ))
        }))
    }
}

pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, ApiError> {
    let response = Request::get(path).send().await.map_err(|_| {
        error("Cannot reach the local controller. Check that `homelab serve` is running.")
    })?;
    decode(response).await
}

pub async fn post<T: DeserializeOwned>(path: &str, value: &impl Serialize) -> Result<T, ApiError> {
    let response = Request::post(path)
        .json(value)
        .map_err(|_| error("Cannot encode this request."))?
        .send()
        .await
        .map_err(|_| {
            error("Cannot reach the local controller. Check that `homelab serve` is running.")
        })?;
    decode(response).await
}
