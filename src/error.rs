use thiserror::Error;
#[derive(Clone, Debug, Error)]
#[expect(
    clippy::exhaustive_enums,
    reason = "Application error variants are closed and keep the AppError API explicit."
)]
pub enum AppError {
    #[error("{0}")]
    Client(String),
    #[error("configuration error: {0}")]
    Config(String),
    #[error("{0}")]
    Upstream(String),
    #[error("internal server error: {0}")]
    Internal(String),
}
impl AppError {
    pub(crate) fn into_tool_error(self) -> Result<String, Self> {
        match self {
            Self::Client(message) => Ok(message),
            error @ (Self::Config(_) | Self::Upstream(_) | Self::Internal(_)) => Err(error),
        }
    }
    #[inline]
    #[must_use]
    pub fn client<Message>(message: Message) -> Self
    where
        Message: Into<String>,
    {
        Self::Client(message.into())
    }
    #[inline]
    #[must_use]
    pub fn config<Message>(message: Message) -> Self
    where
        Message: Into<String>,
    {
        Self::Config(message.into())
    }
    #[inline]
    #[must_use]
    pub fn upstream<Message>(message: Message) -> Self
    where
        Message: Into<String>,
    {
        Self::Upstream(message.into())
    }
    #[inline]
    #[must_use]
    pub fn internal<Message>(message: Message) -> Self
    where
        Message: Into<String>,
    {
        Self::Internal(message.into())
    }
    #[inline]
    #[must_use]
    #[expect(
        clippy::pattern_type_mismatch,
        reason = "Matching borrowed variants keeps client messages available without moving self."
    )]
    pub fn client_message(&self) -> String {
        match self {
            Self::Client(message) | Self::Upstream(message) | Self::Config(message) => {
                message.clone()
            }
            Self::Internal(_) => {
                "Unexpected server error. Retry the request or contact the service operator."
                    .to_owned()
            }
        }
    }
}
impl From<reqwest::Error> for AppError {
    #[inline]
    fn from(error: reqwest::Error) -> Self {
        let mut cause = core::error::Error::source(&error);
        while let Some(source) = cause {
            if let Some(application_error) = source.downcast_ref::<Self>() {
                return application_error.clone();
            }
            cause = source.source();
        }
        if error.is_timeout() {
            return Self::upstream("upstream request timed out. Retry later.");
        }
        Self::upstream("Could not reach upstream service. Check network connectivity and retry.")
    }
}
#[inline]
#[must_use]
pub fn http_service_error(service: &str, status_code: u16) -> AppError {
    if matches!(status_code, 401 | 403) {
        return AppError::client(format!(
            "{service} request was rejected. Check the API key header and permissions."
        ));
    }
    if status_code == 429 {
        return AppError::upstream(format!(
            "{service} rate limit was reached. Retry later or use another API key."
        ));
    }
    if (400..500).contains(&status_code) {
        return AppError::client(format!(
            "{service} rejected the request with HTTP {status_code}."
        ));
    }
    let message = format!(
        "{service} returned HTTP {status_code}. Retry later or contact the upstream service."
    );
    if status_code >= 500 {
        AppError::upstream(message)
    } else {
        AppError::client(message)
    }
}
