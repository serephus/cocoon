use std::sync::Arc;

use topcoat::context::{Cx, context};

use crate::bot::Messenger;
use crate::config::Config;
use crate::store::DbPool;

/// Shared application state handed to the webhook handler and background tasks.
#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub config: Arc<Config>,
    pub messenger: Arc<dyn Messenger>,
    /// The bot's @username, used to build deep links (empty if unknown).
    pub bot_username: Arc<str>,
}

/// Borrow the application state registered on the Topcoat router.
pub fn state(cx: &Cx) -> &AppState {
    context::<AppState>(cx)
}
