use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Error as AnyError, Result};
use ureq::http::Response;
use ureq::{Agent, Body};

pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>>;
    fn post(&self, url: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>, PostError>;

    fn download(&self, url: &str, dest: &Path) -> Result<()> {
        fs::write(dest, self.get(url)?).with_context(|| format!("writing {}", dest.display()))
    }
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
const DOWNLOAD_LIMIT: u64 = 16 * 1024 * 1024 * 1024;
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

pub struct WebHttp {
    agent: Agent,
}

impl WebHttp {
    pub fn new() -> WebHttp {
        let config = Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(IDLE_TIMEOUT))
            .timeout_per_read(Some(IDLE_TIMEOUT))
            .user_agent(concat!("squall/", env!("CARGO_PKG_VERSION")))
            .build();
        WebHttp {
            agent: Agent::new_with_config(config),
        }
    }
}

impl WebHttp {
    fn request(&self, url: &str) -> Result<Response<Body>> {
        match self.agent.get(url).call() {
            Ok(response) => Ok(response),
            Err(ureq::Error::StatusCode(code)) => {
                Err(AnyError::new(StatusError(code)).context(format!("request to {url} failed")))
            }
            Err(error) => Err(anyhow!("request to {url} failed: {error}")),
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
        self.request(url)?
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .map_err(|error| anyhow!("reading {url} failed: {error}"))
    }

    fn download(&self, url: &str, dest: &Path) -> Result<()> {
        let mut response = self.request(url)?;
        let mut reader = response
            .body_mut()
            .with_config()
            .limit(DOWNLOAD_LIMIT)
            .reader();
        let mut file =
            File::create(dest).with_context(|| format!("creating {}", dest.display()))?;
        io::copy(&mut reader, &mut file).with_context(|| format!("reading {url} failed"))?;
        file.sync_all()?;
        Ok(())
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
