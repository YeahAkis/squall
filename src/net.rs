use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use anyhow::{anyhow, Error as AnyError, Result};
use ureq::Agent;

pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>>;
    fn post(&self, url: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>, PostError>;
}

#[derive(Debug)]
pub enum PostError {
    TooLarge,
    Other(anyhow::Error),
}

impl Display for PostError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            PostError::TooLarge => formatter.write_str("the upload is too large"),
            PostError::Other(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for PostError {}

#[derive(Debug)]
pub struct StatusError(pub u16);

impl Display for StatusError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "the server answered with status {}", self.0)
    }
}

impl Error for StatusError {}

pub fn status_of(error: &anyhow::Error) -> Option<u16> {
    error.downcast_ref::<StatusError>().map(|status| status.0)
}

const BODY_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

pub struct WebHttp {
    agent: Agent,
}

impl WebHttp {
    pub fn new() -> WebHttp {
        let config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .user_agent(concat!("squall/", env!("CARGO_PKG_VERSION")))
            .build();
        WebHttp {
            agent: Agent::new_with_config(config),
        }
    }
}

impl Default for WebHttp {
    fn default() -> WebHttp {
        WebHttp::new()
    }
}

impl Http for WebHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        let mut response = match self.agent.get(url).call() {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(code)) => {
                return Err(
                    AnyError::new(StatusError(code)).context(format!("request to {url} failed"))
                )
            }
            Err(error) => return Err(anyhow!("request to {url} failed: {error}")),
        };
        let bytes = response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .map_err(|error| anyhow!("reading {url} failed: {error}"))?;
        Ok(bytes)
    }

    fn post(&self, url: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>, PostError> {
        let result = self.agent.post(url).content_type(content_type).send(body);
        let mut response = match result {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(413)) => return Err(PostError::TooLarge),
            Err(error) => {
                return Err(PostError::Other(anyhow!(
                    "request to {url} failed: {error}"
                )))
            }
        };
        response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .map_err(|error| PostError::Other(anyhow!("reading {url} failed: {error}")))
    }
}
